// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The connection to a mail server: it carries what `smooth_core::mail` says, one thread for each mailbox, and rests until
//! the server or somebody here has something to say.
use crate::{secret, util, Post};
use smooth_core::config::Mailbox;
use smooth_core::kinds::{Kind, Sorting};
use smooth_core::mail::{self, Action, Kept, Mark, Order, Session, Way};
use smooth_core::pass::Pass;
use smooth_core::quiet::{self, Care};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{h, Error, HSTRING};
use windows::Networking::HostName;
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket};
use windows::Security::Cryptography::Certificates::ChainValidationResult;
use windows::Storage::Streams::{Buffer, DataReader, DataWriter, IBuffer, InputStreamOptions};

#[derive(Clone, PartialEq)]
pub enum Status {
    Connecting,
    Connected,
    Offline,
    BridgeDown,
    Confirm(String),
    ChangedCertificate,
    Rejected,
    /// It wants a password made for programs, and this was none.
    AppPassword,
    /// The mailbox lets no program in until somebody allows it there.
    ImapOff,
    Credential,
    Protocol,
}

pub enum Event {
    State(Status),
    /// A code in the message with this number, which has just come, and how it got here.
    Code(u32, String, Course),
    /// The one link such a message was sent for. It has no code in it.
    Pass(u32, Pass, Course),
    /// What is in the inbox, or what has become of something that was asked for.
    News(Action),
}

/// By which way something was heard of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Road {
    /// The server said so by itself.
    Told,
    /// Somebody asked: with `NOOP`, by opening the inbox once more, or for its next number with `STATUS`.
    Asked,
    Opened,
    Counted,
    /// It came while the line was down.
    Missed,
    /// A program on this PC showed a notification.
    Notice,
}
/// The times of a code on its way here, and nothing else about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Course {
    pub road: Road,
    /// When it was known that there is something, and when its words were here.
    pub heard: Instant,
    pub known: Instant,
}
impl Course {
    pub fn now(road: Road) -> Self {
        Self { road, heard: Instant::now(), known: Instant::now() }
    }
}

fn target(account: &Mailbox) -> String {
    format!("ButterSmooth/IMAP/{}/{}", account.server, account.user)
}

pub fn remember(account: &Mailbox, password: String) -> bool {
    // What is only played leaves nothing in Windows.
    mail::valid(account) && (rehearsal().is_some() || secret::keep(&target(account), password))
}

pub fn forget(account: &Mailbox) -> bool {
    mail::valid(account) && (rehearsal().is_some() || secret::forget(&target(account)))
}

fn login(account: &Mailbox, user: &str) -> Result<String, Status> {
    secret::read(&target(account), |password| mail::login(user, password)).flatten().ok_or(Status::Credential)
}

impl From<Error> for Status {
    fn from(_: Error) -> Self {
        Self::Offline
    }
}

impl From<mail::Error> for Status {
    fn from(error: mail::Error) -> Self {
        match error {
            mail::Error::Rejected => Self::Rejected,
            mail::Error::AppPassword => Self::AppPassword,
            mail::Error::ImapOff => Self::ImapOff,
            mail::Error::Protocol => Self::Protocol,
            mail::Error::Closed => Self::Offline,
            mail::Error::ChangedCertificate => Self::ChangedCertificate,
        }
    }
}

struct Socket(StreamSocket);

/// How long a server may take to answer the door. Windows waits for ever for one that has opened it and says nothing.
const DOOR: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 40 });
/// Wait for something Windows does, but not for ever. What was not done by then ends with the socket.
fn within<T: Send + 'static>(begin: impl FnOnce(Sender<windows::core::Result<T>>) -> windows::core::Result<()>) -> Result<T, Status> {
    let (to, done) = channel();
    begin(to)?;
    Ok(done.recv_timeout(DOOR).map_err(|_| Status::Offline)??)
}

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

impl Socket {
    /// Without any protection, to a server of our own on this PC.
    fn plain(port: u16) -> Result<Self, Status> {
        let socket = Self(StreamSocket::new()?);
        let host = HostName::CreateHostName(h!("127.0.0.1"))?;
        let port = HSTRING::from(port.to_string());
        within(|to| socket.0.ConnectWithProtectionLevelAsync(&host, &port, SocketProtectionLevel::PlainSocket)?.when(move |r| drop(to.send(r))))?;
        Ok(socket)
    }

    fn connect(server: &str) -> Result<Self, Status> {
        let socket = Self(StreamSocket::new()?);
        let control = socket.0.Control()?;
        control.SetMinProtectionLevel(SocketProtectionLevel::Tls12)?;
        control.SetKeepAlive(true)?;
        if let Some(port) = mail::bridge_port(server) {
            let exceptions = control.IgnorableServerCertificateErrors()?;
            exceptions.Append(ChainValidationResult::Untrusted)?;
            exceptions.Append(ChainValidationResult::InvalidName)?;
            let host = HostName::CreateHostName(h!("127.0.0.1"))?;
            let port = HSTRING::from(port.to_string());
            within(|to| socket.0.ConnectAsync(&host, &port)?.when(move |r| drop(to.send(r)))).map_err(|_| Status::BridgeDown)?;
        } else {
            let host = HostName::CreateHostName(&HSTRING::from(server))?;
            within(|to| socket.0.ConnectWithProtectionLevelAsync(&host, h!("993"), SocketProtectionLevel::Tls12)?.when(move |r| drop(to.send(r))))?;
        }
        Ok(socket)
    }

    fn upgrade(&self) -> Result<String, Status> {
        let host = HostName::CreateHostName(h!("127.0.0.1"))?;
        within(|to| self.0.UpgradeToSslAsync(SocketProtectionLevel::Tls12, &host)?.when(move |r| drop(to.send(r))))?;
        let certificate = self.0.Information()?.ServerCertificate()?;
        let hash = certificate.GetHashValueWithAlgorithm(h!("SHA256"))?;
        Ok(hash.iter().map(|byte| format!("{byte:02X}")).collect())
    }

    fn write(&self, command: &str) -> Result<(), Status> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(command.as_bytes())?;
        let count = within(|to| self.0.OutputStream()?.WriteAsync(&writer.DetachBuffer()?)?.when(move |r| drop(to.send(r))))?;
        if count as usize != command.len() {
            return Err(Status::Offline);
        }
        Ok(())
    }

    fn read(&self, wake: Sender<Wake>, attempt: u64) -> Result<(), Status> {
        fn bytes(buffer: IBuffer) -> windows::core::Result<Vec<u8>> {
            let mut bytes = vec![0; buffer.Length()? as usize];
            DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
            Ok(bytes)
        }
        const MOST: u32 = 65_536;
        self.0.InputStream()?.ReadAsync(&Buffer::Create(MOST)?, MOST, InputStreamOptions::Partial)?.when(move |result| {
            let _ = wake.send(Wake::Data(attempt, result.and_then(bytes).unwrap_or_default()));
        })?;
        Ok(())
    }
}

enum Wake {
    Stop,
    Do(u32, Order),
    Refresh,
    /// Is the line still alive?
    Probe,
    /// It is not, for certain.
    Renew,
    /// A code may be on its way. Ask for this long.
    Expect(Duration),
    /// It is here, or nobody waits for it any more.
    Enough,
    /// Ask quietly, so often. See `smooth_core::quiet`.
    Pace(Option<Duration>),
    /// Whether the mails are to be sorted at all, and whether somebody may have sorted them otherwise by now.
    Sort(bool),
    SortAgain,
    More(Kind),
    /// The connection with this number that asks is no more, or it is time for another.
    Over(u64),
    Data(u64, Vec<u8>),
}

pub struct Watch {
    pub id: u64,
    wake: Sender<Wake>,
    /// The mailbox was given up.
    over: Arc<AtomicBool>,
}

impl Watch {
    /// Do something about a message of this series. What comes of it is told, also if there is no connection. `false`: nobody
    /// is there any more who could do it.
    pub fn order(&self, series: u32, order: Order) -> bool {
        self.tell(Wake::Do(series, order))
    }
    fn tell(&self, what: Wake) -> bool {
        // What was sent before it was over is still answered. After that nobody may read it any more.
        self.wake.send(what).is_ok() && !self.over.load(Ordering::SeqCst)
    }
    /// Tell what is in the inbox now, and connect at once if the line is down. It ends with `Fresh` or with a state that is not
    /// `Connected`. `false`: it was given up, and nobody listens any more.
    pub fn refresh(&self) -> bool {
        self.tell(Wake::Refresh)
    }
    /// Something has happened after which a line may be dead without anybody noticing, or there may be a way to the server again. One
    /// question shows it, and a dead line is made anew at once.
    pub fn probe(&self) -> bool {
        self.tell(Wake::Probe)
    }
    /// The computer has slept: whatever line there was is gone. What came meanwhile is new. `false`: it was given up.
    pub fn renew(&self) -> bool {
        self.tell(Wake::Renew)
    }
    /// Somebody seems to wait for a code. If this server tells late what has come, it is asked once a second for this long, on a
    /// connection of its own.
    pub fn expect(&self, long: Duration) {
        self.tell(Wake::Expect(long));
    }
    pub fn enough(&self) {
        self.tell(Wake::Enough);
    }
    /// Ask a mailbox at Google quietly, so often, until something else is said. At rest nothing runs for it.
    pub fn pace(&self, every: Option<Duration>) {
        self.tell(Wake::Pace(every));
    }
    /// Sort the mails from now on, or leave that.
    pub fn sort(&self, on: bool) {
        self.tell(Wake::Sort(on));
    }
    /// Somebody looks at the inbox. If the server sorts it, ask how it is sorted now.
    pub fn sort_again(&self) {
        self.tell(Wake::SortAgain);
    }
    /// Somebody looks at the mails of this sort: fetch as many of it as there are of the main ones. Asked for again, nothing happens.
    pub fn more(&self, kind: Kind) {
        self.tell(Wake::More(kind));
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.wake.send(Wake::Stop);
    }
}

struct Worker {
    account: Mailbox,
    post: Post<(u64, Event)>,
    id: u64,
    wake: Sender<Wake>,
    input: Receiver<Wake>,
    attempt: u64,
    /// Where a server for tries listens, see `rehearsal`.
    plain: Option<u16>,
    /// It has worked before, so it is a mail server and lets us in.
    worked: Cell<bool>,
    /// The line there is now has led to an inbox.
    up: Cell<bool>,
    /// Somebody wants to see what there is now.
    asked: Cell<bool>,
    /// The line is to be made anew without a pause.
    renew: Cell<bool>,
    /// Where the last line had got to.
    mark: Cell<Option<Mark>>,
    /// This server forgets what is sent together.
    patient: Cell<bool>,
    /// The connection that asks, and its number.
    asks: RefCell<Option<(u64, Sender<Wake>)>>,
    /// Until when it does so once a second, and how often otherwise.
    burst: Cell<Instant>,
    pace: Cell<Option<Duration>>,
    care: Arc<Mutex<Care>>,
    /// The mails are to be sorted, and what is known about how the server does it.
    sorts: Cell<bool>,
    sorting: Sorting,
    /// What the last line knew of the inbox.
    kept: RefCell<Kept>,
    over: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        // Whoever waits for something has to know that nobody works on it any more.
        self.over.store(true, Ordering::SeqCst);
        self.ask_no_more();
        for event in self.input.try_iter() {
            if let Wake::Do(_, order) = event {
                self.say(Event::News(Action::Failed(order)));
            }
        }
        if std::thread::panicking() {
            self.say(Event::State(Status::Protocol));
        }
    }
}

impl Worker {
    fn say(&self, event: Event) {
        (self.post)((self.id, event));
    }
    fn login(&self, user: &str) -> Result<String, Status> {
        sign_in(&self.account, self.plain, user)
    }
    /// The address whose mails are sorted, if they are.
    fn sorts(&self) -> Option<String> {
        self.sorts.get().then(|| self.account.user.clone())
    }
    /// Ask once a second for so long.
    fn expect(&self, session: &Session, user: &str, long: Duration) {
        self.burst.set(Instant::now() + long);
        if !self.pass_on(Wake::Expect(long)) {
            self.tend(session, user);
        }
    }
    fn enough(&self) {
        self.burst.set(Instant::now());
        self.pass_on(Wake::Enough);
    }
    /// `false`: nobody is there who asks.
    fn pass_on(&self, what: Wake) -> bool {
        self.asks.borrow().as_ref().is_some_and(|a| a.1.send(what).is_ok())
    }
    fn ask_no_more(&self) {
        self.pass_on(Wake::Stop);
        self.asks.take();
    }
    /// See to it that somebody asks, if that is wanted. The line here goes on listening, so whatever goes wrong there only costs what
    /// it would have been faster.
    fn tend(&self, session: &Session, user: &str) {
        let (now, google) = (Instant::now(), session.googles());
        let burst = self.burst.get() > now && session.tells_late();
        if self.asks.borrow().is_some() || !burst && (self.pace.get().is_none() || !google) {
            return;
        }
        let Some(mark) = session.mark() else { return };
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let (wake, input) = channel();
        self.asks.replace(Some((n, wake.clone())));
        let (post, id, home) = (self.post.clone(), self.id, self.wake.clone());
        let mut a = Asker {
            account: self.account.clone(),
            user: user.into(),
            plain: self.plain,
            say: Box::new(move |e| post((id, e))),
            wake,
            input,
            google,
            burst: self.burst.get(),
            pace: self.pace.get(),
            care: self.care.clone(),
            sorts: self.sorts(),
            sorting: self.sorting.clone(),
        };
        // For a quiet question it may be too soon to sign in again.
        let rests = if burst { Duration::ZERO } else { self.care.lock().unwrap().rests(now) };
        util::thread("mail asks", move || {
            if rests.is_zero() {
                a.asks(mark);
            } else {
                a.waits(now + rests);
            }
            let _ = home.send(Wake::Over(n));
        });
    }

    fn run(&self, user: &str) -> Result<(), Status> {
        let (socket, session) = match self.plain {
            Some(port) => (Socket::plain(port)?, Session::default()),
            None => (Socket::connect(&self.account.server)?, if mail::bridge_port(&self.account.server).is_some() { Session::bridge() } else { Session::default() }),
        };
        let mut session = session.since(self.mark.get(), util::now());
        session.patient = self.patient.get();
        (session.sorts, session.sorting) = (self.sorts(), self.sorting.clone());
        session.memory = self.kept.take();
        self.up.set(false);
        if self.asked.take() {
            session.refresh();
        }
        let end = self.talk(&socket, &mut session, user);
        self.kept.replace(std::mem::take(&mut session.memory));
        self.asked.set(session.refreshing());
        self.patient.set(session.patient || session.forgotten());
        if self.up.get() {
            self.mark.set(session.mark());
        }
        session.undone().into_iter().for_each(|order| self.say(Event::News(Action::Failed(order))));
        end
    }

    fn talk(&self, socket: &Socket, session: &mut Session, user: &str) -> Result<(), Status> {
        let mut pending = false;
        let born = Instant::now();
        let mut deadline = born + session.timeout();
        let (mut heard, mut listened) = (born, false);
        loop {
            if !pending {
                socket.read(self.wake.clone(), self.attempt)?;
                pending = true;
            }
            let before = session.timeout();
            let actions = match self.input.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Wake::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Ok(Wake::Data(attempt, _)) if attempt != self.attempt => continue,
                Ok(Wake::Do(series, order)) => session.order(series, order),
                Ok(Wake::Refresh) => session.refresh(),
                Ok(Wake::Probe) => session.probe(),
                // One that is as young as that was made after it.
                Ok(Wake::Renew) if born.elapsed() < Duration::from_secs(3) => session.probe(),
                Ok(Wake::Renew) => {
                    // The other line is as dead as this one.
                    self.ask_no_more();
                    self.renew.set(true);
                    return Err(Status::Offline);
                }
                Ok(Wake::Expect(long)) => {
                    self.expect(session, user, long);
                    // Whoever waits for a code cannot wait until a dead line is noticed.
                    session.probe()
                }
                Ok(Wake::Enough) => {
                    self.enough();
                    continue;
                }
                Ok(Wake::Pace(every)) => {
                    self.pace.set(every);
                    if !self.pass_on(Wake::Pace(every)) {
                        self.tend(session, user);
                    }
                    continue;
                }
                Ok(Wake::Sort(on)) => {
                    self.sort(on);
                    session.sorts = self.sorts();
                    if !on {
                        session.unsort();
                        continue;
                    }
                    // The list says too little about them until now.
                    session.refresh()
                }
                Ok(Wake::SortAgain) => session.sort_again(),
                Ok(Wake::More(kind)) => session.more(kind),
                Ok(Wake::Over(n)) => {
                    self.over(n);
                    self.tend(session, user);
                    continue;
                }
                Ok(Wake::Data(_, bytes)) => {
                    if bytes.is_empty() {
                        return Err(Status::Offline);
                    }
                    pending = false;
                    session.receive(&bytes)?
                }
                Err(RecvTimeoutError::Timeout) => vec![session.elapsed()?],
            };
            if !actions.is_empty() || before != session.timeout() {
                deadline = Instant::now() + session.timeout();
            }
            for action in actions {
                match action {
                    Action::Upgrade => {
                        let hash = socket.upgrade()?;
                        if !session.verify(&hash, self.account.fingerprint.as_deref())? {
                            return Err(Status::Confirm(hash));
                        }
                        secret::wiped(self.login(user)?, |s| socket.write(s))?;
                    }
                    Action::Login => secret::wiped(self.login(user)?, |s| socket.write(s))?,
                    Action::Send(command) => {
                        // From here on the way of what is new is ours.
                        if command.contains("UID FETCH") && command.contains(":4294967295") {
                            heard = Instant::now();
                        }
                        listened |= command.starts_with("DONE");
                        socket.write(&command)?;
                    }
                    Action::Connected => {
                        self.worked.set(true);
                        self.up.set(true);
                        self.say(Event::State(Status::Connected));
                        self.tend(session, user);
                    }
                    Action::Code(uid, code) => self.say(Event::Code(uid, code, Course { road: if listened { Road::Told } else { Road::Missed }, heard, known: Instant::now() })),
                    Action::Pass(uid, pass) => self.say(Event::Pass(uid, pass, Course { road: if listened { Road::Told } else { Road::Missed }, heard, known: Instant::now() })),
                    news => self.say(Event::News(news)),
                }
            }
        }
    }

    fn sort(&self, on: bool) {
        self.sorts.set(on);
        self.pass_on(Wake::Sort(on));
    }
    fn over(&self, n: u64) {
        self.asks.borrow_mut().take_if(|a| a.0 == n);
    }

    fn watch(mut self) {
        if !mail::valid(&self.account) {
            self.say(Event::State(Status::Protocol));
            return;
        }
        let mut delay = 5;
        let mut again = false;
        // A line that has lasted for so long has only come to its end. There is nothing to wait for.
        const LASTED: Duration = Duration::from_secs(60);
        let account = self.account.clone();
        let mut names = mail::names(&account).into_iter().peekable();
        loop {
            let Some(&user) = names.peek() else { return };
            self.attempt += 1;
            let (start, patient) = (Instant::now(), self.patient.get());
            let Err(status) = self.run(user) else { return };
            if status == Status::Rejected {
                names.next();
                if names.peek().is_some() {
                    continue;
                }
            }
            // Asking for news showed that the line had been dead for a while, as it is when a PC has slept. A new one is the
            // answer somebody waits for. Only once: a server that hangs up again and again is not knocked at without a break.
            let lasted = start.elapsed() > LASTED || self.patient.get() && !patient;
            again = status == Status::Offline && (self.asked.get() || lasted) && self.up.get() && !again;
            if self.renew.take() || again {
                continue;
            }
            self.asked.set(false);
            if start.elapsed() > Duration::from_secs(300) {
                delay = 5;
            }
            if status == Status::BridgeDown {
                delay = delay.max(60);
            }
            // One strange answer is no reason to give up a mailbox that has worked.
            let retry = matches!(status, Status::Offline | Status::BridgeDown) || status == Status::Protocol && self.worked.get();
            self.say(Event::State(status));
            if !retry {
                return;
            }
            let retry_at = Instant::now() + Duration::from_secs(delay);
            while let Ok(event) = self.input.recv_timeout(retry_at.saturating_duration_since(Instant::now())) {
                match event {
                    Wake::Stop => return,
                    Wake::Do(_, order) => self.say(Event::News(Action::Failed(order))),
                    Wake::Refresh => {
                        self.asked.set(true);
                        break;
                    }
                    // The way may be free again, or somebody waits for it. The pauses begin anew.
                    Wake::Probe | Wake::Renew => {
                        delay = 0;
                        break;
                    }
                    // Whoever asks once a second is sent out as soon as there is a line.
                    Wake::Expect(long) => {
                        self.burst.set(Instant::now() + long);
                        self.pass_on(Wake::Expect(long));
                        delay = 0;
                        break;
                    }
                    Wake::Enough => self.enough(),
                    Wake::Pace(every) => {
                        self.pace.set(every);
                        self.pass_on(Wake::Pace(every));
                    }
                    Wake::Sort(on) => self.sort(on),
                    Wake::Over(n) => self.over(n),
                    Wake::Data(..) | Wake::SortAgain | Wake::More(_) => {}
                }
            }
            delay = (delay * 2).clamp(5, 600);
        }
    }
}

fn sign_in(account: &Mailbox, plain: Option<u16>, user: &str) -> Result<String, Status> {
    match plain {
        Some(_) => mail::login(user, "rehearsal").ok_or(Status::Credential),
        None => login(account, user),
    }
}
/// Between two questions while somebody waits for a code.
const BURST: Duration = Duration::from_secs(1);

/// A second connection to a mailbox. It asks whether something has come, as the one that listens may be told late.
struct Asker {
    account: Mailbox,
    user: String,
    plain: Option<u16>,
    say: Box<dyn Fn(Event) + Send>,
    wake: Sender<Wake>,
    input: Receiver<Wake>,
    google: bool,
    burst: Instant,
    pace: Option<Duration>,
    care: Arc<Mutex<Care>>,
    sorts: Option<String>,
    sorting: Sorting,
}
impl Asker {
    /// Something was said that is not from the server. `false`: it is over.
    fn hears(&mut self, what: Wake) -> bool {
        match what {
            Wake::Stop => return false,
            Wake::Expect(long) => self.burst = Instant::now() + long,
            Wake::Enough => self.burst = Instant::now(),
            Wake::Pace(every) => self.pace = every,
            Wake::Sort(on) => self.sorts = on.then(|| self.account.user.clone()),
            _ => {}
        }
        true
    }
    fn hurries(&self) -> bool {
        self.burst > Instant::now()
    }
    /// Until it may sign in again, or somebody waits for a code. Nothing runs meanwhile.
    fn waits(&mut self, until: Instant) {
        while let Ok(what) = self.input.recv_timeout(until.saturating_duration_since(Instant::now())) {
            if !self.hears(what) || self.hurries() {
                return;
            }
        }
    }
    fn asks(&mut self, mark: Mark) {
        let mut met = false;
        self.care.lock().unwrap().signs_in(Instant::now());
        // Whoever cannot get there at all has no quarrel with the server. And at rest it may hang up when it likes.
        if self.line(mark, &mut met).is_err() && met && (self.pace.is_some() || self.hurries()) {
            self.care.lock().unwrap().trouble(Instant::now());
        }
    }
    /// How long until the next question. All mailboxes are asked at the same moments.
    fn next(&self) -> Option<Duration> {
        static BEGUN: OnceLock<Instant> = OnceLock::new();
        if self.hurries() {
            return Some(BURST);
        }
        let now = Instant::now();
        let every = self.care.lock().unwrap().every(self.pace.filter(|_| self.google), now)?;
        Some(quiet::next(BEGUN.get_or_init(|| now).elapsed(), every))
    }
    fn line(&mut self, mark: Mark, met: &mut bool) -> Result<(), Status> {
        let socket = match self.plain {
            Some(port) => Socket::plain(port)?,
            None => Socket::connect(&self.account.server)?,
        };
        let mut session = Session::asking(mark);
        (session.google, session.sorting) = (self.google, self.sorting.clone());
        let (mut pending, mut sent, mut answered, mut opened) = (false, Instant::now(), true, false);
        let mut deadline = Some(sent + session.timeout());
        loop {
            if !pending {
                socket.read(self.wake.clone(), 0)?;
                pending = true;
            }
            let heard = match deadline {
                Some(t) => self.input.recv_timeout(t.saturating_duration_since(Instant::now())),
                // Nobody is at the PC. The line stays, as signing in again would cost more, and the server ends it some day.
                None => self.input.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            session.quiet = !self.hurries();
            session.sorts.clone_from(&self.sorts);
            let actions = match heard {
                Ok(Wake::Data(_, bytes)) if bytes.is_empty() => return Err(Status::Offline),
                Ok(Wake::Data(_, bytes)) => {
                    (pending, *met) = (false, true);
                    if !std::mem::replace(&mut answered, true) && opened && sent.elapsed() > quiet::SLOW {
                        self.care.lock().unwrap().trouble(Instant::now());
                    }
                    let rested = session.resting();
                    let actions = session.receive(&bytes)?;
                    if rested && session.resting() && actions.is_empty() {
                        // It has said something by itself. The next question is due when it was.
                        continue;
                    }
                    actions
                }
                Ok(what) => {
                    let hurried = self.hurries();
                    if !self.hears(what) {
                        return Ok(());
                    }
                    if !session.resting() {
                        continue;
                    }
                    session.quiet = !self.hurries();
                    if self.hurries() && !hurried {
                        vec![session.elapsed()?]
                    } else {
                        vec![]
                    }
                }
                Err(_) => vec![session.elapsed()?],
            };
            for action in actions {
                match action {
                    Action::Login => secret::wiped(sign_in(&self.account, self.plain, &self.user)?, |s| socket.write(s))?,
                    Action::Send(command) => {
                        (sent, answered) = (Instant::now(), false);
                        socket.write(&command)?;
                    }
                    Action::Code(..) | Action::Pass(..) => {
                        let road = match session.way() {
                            Way::Noop => Road::Asked,
                            Way::Opened => Road::Opened,
                            Way::Status => Road::Counted,
                        };
                        let course = Course { road, heard: sent, known: Instant::now() };
                        match action {
                            Action::Code(uid, code) => (self.say)(Event::Code(uid, code, course)),
                            Action::Pass(uid, pass) => (self.say)(Event::Pass(uid, pass, course)),
                            _ => {}
                        }
                    }
                    news @ (Action::New(_) | Action::Kinds(_)) => (self.say)(Event::News(news)),
                    _ => {}
                }
            }
            deadline = if session.resting() {
                opened = true;
                let next = self.next();
                // Another server than Google's is only asked for somebody who waits, and one that has had enough is left alone.
                if next.is_none() && (!self.google || self.pace.is_some()) {
                    return socket.write("Z LOGOUT\r\n");
                }
                next.map(|t| Instant::now() + t)
            } else {
                Some(Instant::now() + session.timeout())
            };
        }
    }
}

/// Builds for trying things out can be sent to a mailbox that is played, on this PC and without a password of anybody.
/// A finished program has no such door.
fn rehearsal() -> Option<u16> {
    match REHEARSED.load(Ordering::Relaxed) {
        0 if cfg!(debug_assertions) => std::env::var("SMOOTH_REHEARSE_MAIL").ok()?.parse().ok(),
        0 => None,
        port => Some(port),
    }
}
/// Only measurements call this, from inside: what they are to tell is how the finished program does.
static REHEARSED: AtomicU16 = AtomicU16::new(0);
pub fn rehearse(port: u16) {
    REHEARSED.store(port, Ordering::Relaxed);
}

/// `sorts`: find out of each mail what sort of mail it is, see `smooth_core::kinds`.
pub fn start(account: Mailbox, sorts: bool, post: Post<(u64, Event)>) -> Watch {
    watch(account, sorts, post, rehearsal())
}
fn watch(account: Mailbox, sorts: bool, post: Post<(u64, Event)>, plain: Option<u16>) -> Watch {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    smooth_core::letter::READER.get_or_init(|| util::code_page);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (wake, input) = channel();
    let over = Arc::new(AtomicBool::new(false));
    let worker = Worker {
        account,
        post,
        id,
        wake: wake.clone(),
        input,
        attempt: 0,
        plain,
        worked: Cell::new(false),
        up: Cell::new(false),
        asked: Cell::new(false),
        renew: Cell::new(false),
        mark: Cell::new(None),
        patient: Cell::new(false),
        asks: RefCell::default(),
        burst: Cell::new(Instant::now()),
        pace: Cell::new(None),
        care: Arc::default(),
        sorts: Cell::new(sorts),
        sorting: Sorting::default(),
        kept: RefCell::default(),
        over: over.clone(),
    };
    util::thread("mail", move || worker.watch());
    Watch { id, wake, over }
}

/// The machines that take the mail of a domain, the first choice first. `None` if nobody could be asked.
pub fn exchanges(domain: &str) -> Option<Vec<String>> {
    use windows::Win32::NetworkManagement::Dns::*;
    let mut found = vec![];
    unsafe {
        let mut all: *mut DNS_RECORDA = std::ptr::null_mut();
        // Records of a kind that nobody has are an answer too.
        let told = DnsQuery_W(&HSTRING::from(domain), DNS_TYPE_MX, DNS_QUERY_STANDARD, None, &mut all, None);
        if told.is_err() && !matches!(told.0, 9003 | 9501) {
            return None;
        }
        let mut next = all as *const DNS_RECORDW;
        while let Some(r) = next.as_ref() {
            if r.wType == DNS_TYPE_MX.0 && !r.Data.MX.pNameExchange.is_null() {
                found.push((r.Data.MX.wPreference, r.Data.MX.pNameExchange.to_string().unwrap_or_default()));
            }
            next = r.pNext;
        }
        DnsFree(Some(all as _), DnsFreeRecordList);
    }
    found.sort();
    Some(found.into_iter().map(|f| f.1).collect())
}

#[cfg(test)]
#[path = "../examples/mailbox.rs"]
mod played;

#[cfg(test)]
mod tests {
    use super::played::{all_sorts, morning, mostly_shops, serve, Mailbox as Played};
    use super::*;
    use smooth_core::letter::Block;
    use smooth_core::mail::Place;
    use std::sync::Mutex;

    /// A mailbox that is played, and what is heard of it.
    struct Try {
        played: played::Shared,
        watch: Watch,
        heard: Receiver<Event>,
    }
    impl Try {
        fn new(m: Played) -> Try {
            Self::far(m, 0, 1 << 20)
        }
        /// The same on a line where every question takes `trip` milliseconds and so many bytes come in one.
        fn far(mut m: Played, trip: u64, rate: usize) -> Try {
            morning(&mut m);
            Self::with(m, trip, rate, false)
        }
        /// The mails are sorted.
        fn sorted(m: Played) -> Try {
            Self::with(m, 0, 1 << 20, true)
        }
        fn with(m: Played, trip: u64, rate: usize, sorts: bool) -> Try {
            let played = Arc::new(Mutex::new(m));
            let mut port = serve(0, played.clone());
            if trip > 0 {
                port = played::far(port, Duration::from_millis(trip), rate);
            }
            let (tx, heard) = channel();
            let account = Mailbox { user: "moi@exemple.fr".into(), server: "imap.exemple.fr".into(), enabled: true, ..Default::default() };
            let watch = watch(account, sorts, Arc::new(move |e: (u64, Event)| drop(tx.send(e.1))), Some(port));
            Try { played, watch, heard }
        }
        /// The next thing that is said and fits.
        fn hear<T>(&self, f: impl Fn(Event) -> Option<T>) -> T {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                let e = self.heard.recv_timeout(end.saturating_duration_since(Instant::now())).expect("nothing was said");
                if let Some(x) = f(e) {
                    return x;
                }
            }
        }
        fn news<T>(&self, f: impl Fn(Action) -> Option<T>) -> T {
            self.hear(|e| if let Event::News(a) = e { f(a) } else { None })
        }
        fn done(&self, order: Order) {
            self.watch.order(7, order);
            assert_eq!(self.news(|a| matches!(a, Action::Done(_) | Action::Failed(_)).then_some(a)), Action::Done(order));
        }
        fn uids(&self, folder: usize) -> Vec<u32> {
            self.played.lock().unwrap().folders[folder].2.iter().map(|m| m.uid).collect()
        }
    }

    const NOW: &str = "27-Dec-2026 11:00:00 +0100";
    /// Let a code come, and say how long it took to be known here, and by which way.
    fn comes(t: &Try, code: &str, long: usize) -> (f64, Road) {
        let start = Instant::now();
        t.played.lock().unwrap().put("Acme <a@acme.example>", "Bienvenue", NOW, false, &played::code_mail(code, long));
        let end = start + Duration::from_secs(40);
        loop {
            match t.heard.recv_timeout(end.saturating_duration_since(Instant::now())).expect("nothing was said") {
                Event::Code(_, c, course) if c == code => return (start.elapsed().as_secs_f64() * 1000.0, course.road),
                _ => {}
            }
        }
    }
    /// A code comes, on a server that keeps it from those who only listen for `late` seconds, as Google is said to do.
    #[test]
    fn a_server_that_tells_late_is_asked() {
        let count = |t: &Try, what: &str| t.played.lock().unwrap().said.iter().filter(|s| s.starts_with(what)).count();
        let t = Try::far(Played { late: Duration::from_secs(20), ..Played::google() }, 100, 1 << 20);
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        t.watch.expect(Duration::from_secs(60));
        // The connection for it takes a moment, and it is there before the code is sent.
        std::thread::sleep(Duration::from_millis(700));
        let mut took = vec![];
        for n in 0..2 {
            let (ms, road) = comes(&t, &format!("77120{n}"), 20_000);
            assert!(ms < 2500.0 && matches!(road, Road::Asked | Road::Opened), "{ms} {road:?}");
            took.push(ms);
        }
        println!("told 20 s late, asked: known after {took:.0?} ms");
        // It ends when it is told to, and takes nothing with it.
        t.watch.enough();
        std::thread::sleep(Duration::from_millis(1500));
        let asked = count(&t, "NOOP") + count(&t, "EXAMINE");
        std::thread::sleep(Duration::from_millis(1600));
        assert_eq!((count(&t, "NOOP") + count(&t, "EXAMINE"), count(&t, "LOGIN")), (asked, 2));
        // A server that tells at once is not asked at all.
        let t = Try::new(Played { able: "IMAP4rev1 IDLE UIDPLUS", ..Played::google() });
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        t.watch.expect(Duration::from_secs(60));
        assert_eq!(comes(&t, "771209", 0).1, Road::Told);
        assert_eq!(count(&t, "LOGIN"), 1);
    }
    /// The line is down when somebody begins to wait. That is not forgotten until it is there again.
    #[test]
    fn a_server_that_tells_late_is_asked_after_a_pause_too() {
        let t = Try::far(Played { late: Duration::from_secs(20), trips: Some("EXAMINE"), ..Played::google() }, 40, 1 << 20);
        let state = |t: &Try| t.hear(|e| if let Event::State(s) = e { Some(s) } else { None });
        assert!(state(&t) == Status::Offline);
        let start = Instant::now();
        t.watch.expect(Duration::from_secs(60));
        assert!(state(&t) == Status::Connected && start.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(700));
        let (ms, road) = comes(&t, "771200", 2000);
        assert!(ms < 2500.0 && matches!(road, Road::Asked | Road::Opened), "{ms} {road:?}");
        // Nobody waits any more by the time it is back: then it is not asked either.
        let t = Try::far(Played { late: Duration::from_secs(20), trips: Some("EXAMINE"), ..Played::google() }, 40, 1 << 20);
        assert!(state(&t) == Status::Offline);
        t.watch.expect(Duration::ZERO);
        assert!(state(&t) == Status::Connected);
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(t.played.lock().unwrap().said.iter().filter(|s| *s == "LOGIN").count(), 2);
    }
    /// Quietly: small questions, one connection, and nothing at all when nobody is there.
    #[test]
    fn a_server_that_tells_late_is_asked_quietly() {
        let count = |t: &Try, what: &str| t.played.lock().unwrap().said.iter().filter(|s| s.starts_with(what)).count();
        let t = Try::far(Played { late: Duration::from_secs(20), ..Played::google() }, 40, 1 << 20);
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        let every = Duration::from_millis(300);
        t.watch.pace(Some(every));
        std::thread::sleep(Duration::from_millis(900));
        let mut roads = vec![];
        for n in 0..6 {
            let (ms, road) = comes(&t, &format!("77120{n}"), 2000);
            assert!(ms < 1000.0, "{ms} {road:?}");
            roads.push(road);
            std::thread::sleep(Duration::from_millis(100 * (n % 3)));
        }
        println!("{roads:?}");
        assert!(roads.iter().all(|r| matches!(r, Road::Asked | Road::Counted)));
        // Nobody is there: not one question, and the line stays.
        t.watch.pace(None);
        std::thread::sleep(Duration::from_millis(500));
        let all = |t: &Try| t.played.lock().unwrap().said.len();
        let before = all(&t);
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!((all(&t), count(&t, "LOGIN")), (before, 2));
        t.watch.pace(Some(every));
        assert!(comes(&t, "771209", 2000).0 < 1000.0);
        assert_eq!(count(&t, "LOGIN"), 2, "it is the same connection");
        // Somebody waits: once a second does not make it slower, and the quiet questions go on after that.
        t.watch.expect(Duration::from_secs(60));
        assert!(comes(&t, "771210", 2000).0 < 1500.0);
        t.watch.enough();
        assert!(comes(&t, "771211", 2000).0 < 1500.0);
        // It has had enough. The line that listens does not notice, and nobody knocks again.
        {
            let mut m = t.played.lock().unwrap();
            (m.trips, m.always) = (Some("NOOP"), true);
            m.late = Duration::ZERO;
        }
        std::thread::sleep(Duration::from_millis(1500));
        let before = count(&t, "NOOP") + count(&t, "STATUS");
        assert_eq!(comes(&t, "771212", 2000).1, Road::Told);
        assert_eq!((count(&t, "NOOP") + count(&t, "STATUS"), count(&t, "LOGIN")), (before, 2));
        // One that tells at once is not asked.
        let t = Try::new(Played { able: "IMAP4rev1 IDLE UIDPLUS", ..Played::google() });
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        t.watch.pace(Some(every));
        assert_eq!(comes(&t, "771209", 0).1, Road::Told);
        assert_eq!(count(&t, "LOGIN"), 1);
    }
    /// Some small questions to the real one, before anybody has signed in, and the same to one that is played without encryption.
    #[test]
    #[ignore = "measures; connects to Google's public IMAP greeting without logging in"]
    fn what_encryption_adds() {
        use windows::Win32::Foundation::HANDLE;
        // It hangs up on those who ask for longer without signing in.
        const QUESTIONS: usize = 6;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
        }
        let cycles = || {
            let mut n = 0;
            unsafe { QueryProcessCycleTime(HANDLE(-1isize as _), &mut n) };
            n as f64
        };
        let (from, begun) = (cycles(), Instant::now());
        while begun.elapsed().as_millis() < 50 {}
        let per_ms = (cycles() - from) / 50.0;
        let go = |s: Socket| {
            let (wake, input) = channel();
            let hear = || {
                s.read(wake.clone(), 0).ok().unwrap();
                assert!(matches!(input.recv_timeout(Duration::from_secs(10)), Ok(Wake::Data(_, b)) if !b.is_empty()));
            };
            hear();
            let from = cycles();
            for _ in 0..QUESTIONS {
                s.write("N NOOP\r\n").ok().unwrap();
                hear();
                std::thread::sleep(Duration::from_millis(200));
            }
            (cycles() - from) / per_ms / QUESTIONS as f64
        };
        let port = serve(0, Arc::new(Mutex::new(Played::google())));
        println!("one question: {:.3} ms played (its server with it), {:.3} ms encrypted", go(Socket::plain(port).ok().unwrap()), go(Socket::connect("imap.gmail.com").ok().unwrap()));
    }
    #[test]
    #[ignore = "takes 20 seconds"]
    fn a_server_that_tells_late_is_late_if_nobody_asks() {
        let t = Try::far(Played { late: Duration::from_secs(20), ..Played::google() }, 100, 1 << 20);
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        let (ms, road) = comes(&t, "771200", 20_000);
        println!("told 20 s late, not asked: known after {ms:.0} ms");
        assert!(ms > 19_900.0 && road == Road::Told);
    }
    #[test]
    fn what_is_sent_together_and_forgotten_is_sent_again() {
        let t = Try::new(Played { forgets: true, ..Played::google() });
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        // It takes the ten seconds of one try, the first time.
        t.played.lock().unwrap().folders[0].2.iter_mut().for_each(|m| m.at = NOW.into());
        let at = smooth_core::date::Date::of(util::now());
        let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][at.m as usize - 1];
        let s = util::now().rem_euclid(86_400);
        let now = format!("{:02}-{month}-{} {:02}:{:02}:{:02} +0000", at.d, at.y, s / 3600, s / 60 % 60, s % 60);
        t.played.lock().unwrap().put("Acme <a@acme.example>", "Bienvenue", &now, false, &played::code_mail("771200", 0));
        let end = Instant::now() + Duration::from_secs(20);
        let road = loop {
            match t.heard.recv_timeout(end.saturating_duration_since(Instant::now())).expect("it was forgotten") {
                Event::Code(_, _, c) => break c.road,
                Event::State(s) => assert!(s == Status::Connected),
                _ => {}
            }
        };
        assert_eq!(road, Road::Missed);
        // From then on one thing after the other.
        std::thread::sleep(Duration::from_millis(200));
        assert!(comes(&t, "771201", 0).0 < 1000.0);
    }
    #[test]
    fn a_line_that_died_unnoticed_is_found() {
        let t = Try::new(Played::google());
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        // The computer has slept: a new line at once, and nobody hears that there was none.
        std::thread::sleep(Duration::from_millis(3100));
        assert!(t.watch.renew());
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s == Status::Connected) } else { None }));
        assert!(comes(&t, "771200", 0).0 < 1500.0);
    }

    /// From a mail reaching the server to its code being known here, on a line where every question takes `trip`.
    fn race(trip: u64, rate: usize, long: usize) -> f64 {
        let t = Try::far(Played::google(), trip, rate);
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        let go = |n: u32| {
            std::thread::sleep(Duration::from_millis(trip * 3 + 60));
            comes(&t, &format!("77120{n}"), long).0
        };
        (0..5).map(go).fold(f64::MAX, f64::min)
    }
    #[test]
    #[ignore = "measures"]
    fn what_a_code_costs_us() {
        for (trip, rate, long) in [(0, 1 << 20, 2000), (20, 1 << 20, 2000), (50, 1 << 20, 2000), (50, 500, 60_000), (150, 200, 60_000)] {
            println!("{trip:>4} ms there and back, {rate:>8} bytes/ms, page of {long:>6}: {:>6.1} ms", race(trip, rate, long));
        }
    }

    #[test]
    fn a_whole_visit_to_a_mailbox_like_that_of_google() {
        let t = Try::new(Played::google());
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s) } else { None }) == Status::Connected);
        assert_eq!(t.news(|a| if let Action::Places(a, b, c) = a { Some((a, b, c)) } else { None }), (true, true, true));
        let heads = t.news(|a| if let Action::List(7, h) = a { Some(h) } else { None });
        assert_eq!(heads.iter().map(|h| (h.uid, h.seen)).collect::<Vec<_>>(), [(1, true), (2, true), (3, true), (4, false)]);
        assert_eq!((heads[2].name.as_str(), heads[2].subject.as_str(), heads[2].id.as_str()), ("Élodie Marchand", "Les photos de dimanche", "3@exemple.fr"));
        // Reading marks nothing.
        t.watch.order(7, Order::Open(4));
        let l = t.news(|a| if let Action::Letter(4, l) = a { Some(l) } else { None });
        assert_eq!((l.code.as_deref(), &l.blocks[1]), (Some("482913"), &Block::Title("482913".into())));
        assert!(!t.played.lock().unwrap().folders[0].2[3].seen && !t.played.lock().unwrap().said.iter().any(|s| s.starts_with("SELECT") || s.contains("STORE")));
        t.done(Order::Seen(4, true));
        assert!(t.played.lock().unwrap().folders[0].2[3].seen);
        t.done(Order::Seen(4, false));
        assert!(!t.played.lock().unwrap().folders[0].2[3].seen);
        t.done(Order::Move(2, Place::Archive));
        t.done(Order::Move(1, Place::Trash));
        assert_eq!((t.uids(0), t.uids(1), t.uids(2)), (vec![3, 4], vec![2], vec![1]));
        // Something comes while nobody asks, and somebody reads it on the phone.
        t.played.lock().unwrap().put("Bob <b@exemple.fr>", "Ton code est 771204", "27-Dec-2026 11:00:00 +0100", false, "\r\nBonjour\r\n");
        assert_eq!(t.news(|a| if let Action::New(h) = a { Some((h.uid, h.seen)) } else { None }), (5, false));
        assert_eq!(t.hear(|e| if let Event::Code(uid, c, _) = e { Some((uid, c)) } else { None }), (5, "771204".into()));
        // And one from before, without a word to the server that would mark it.
        t.watch.order(7, Order::Glance(4));
        assert_eq!(t.news(|a| if let Action::Glanced(4, c, None) = a { c } else { None }), "482913");
        // One that was sent for a link, told at once and found again later. Nobody goes there.
        let to = "https://acme.example/in?token=eyJhbGciOiJIUzI1NiJ9";
        let body = format!("Content-Type: text/html\r\n\r\n<p>This link expires in 10 minutes.</p><a href=\"{to}\">Sign in now</a>\r\n");
        t.played.lock().unwrap().put("Acme <a@acme.example>", "Sign in to Acme", "27-Dec-2026 11:05:00 +0100", false, &body);
        assert_eq!(t.hear(|e| if let Event::Pass(uid, p, _) = e { Some((uid, p.to().to_string())) } else { None }), (6, to.into()));
        t.watch.order(7, Order::Glance(6));
        assert_eq!(t.news(|a| if let Action::Glanced(6, None, p) = a { p } else { None }).to(), to);
        assert!(!t.played.lock().unwrap().folders[0].2.last().unwrap().seen);
        t.played.lock().unwrap().folders[0].2.pop();
        assert_eq!(t.news(|a| if let Action::Gone(u) = a { Some(u) } else { None }), 6);
        assert!(!t.played.lock().unwrap().folders[0].2[1].seen);
        t.played.lock().unwrap().folders[0].2[2].seen = true;
        assert_eq!(t.news(|a| if let Action::Seen(u, s) = a { Some((u, s)) } else { None }), (5, true));
        t.played.lock().unwrap().folders[0].2.remove(0);
        assert_eq!(t.news(|a| if let Action::Gone(u) = a { Some(u) } else { None }), 3);
        // An order from an inbox that has been numbered anew since is not carried out.
        t.watch.order(6, Order::Move(5, Place::Trash));
        assert_eq!(t.news(Some), Action::Failed(Order::Move(5, Place::Trash)));
        assert_eq!(t.uids(0), [4, 5]);
    }

    #[test]
    fn a_plain_server_is_treated_with_care() {
        let t = Try::new(Played::plain());
        assert_eq!(t.news(|a| if let Action::Places(a, b, c) = a { Some((a, b, c)) } else { None }), (false, true, true));
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        // Somebody else has marked this one and not decided yet.
        t.played.lock().unwrap().folders[0].2[0].deleted = true;
        t.done(Order::Move(3, Place::Trash));
        t.watch.order(7, Order::Move(4, Place::Archive));
        assert_eq!(t.news(|a| matches!(a, Action::Failed(_)).then_some(a)), Action::Failed(Order::Move(4, Place::Archive)));
        assert_eq!((t.uids(0), t.uids(1)), (vec![1, 2, 4], vec![3]));
    }

    fn kinds_of(t: &Try) -> Vec<Kind> {
        t.news(|a| if let Action::List(_, h) = a { Some(h) } else { None }).iter().map(|h| h.kind).collect()
    }
    fn said(t: &Try, what: &str) -> usize {
        t.played.lock().unwrap().said.iter().filter(|s| s.contains(what)).count()
    }
    /// Both ways to sort come to the same for mails that say honestly what they are.
    #[test]
    fn mails_are_sorted_by_google_or_by_what_they_say() {
        let of = |mut m: Played, n: usize| {
            all_sorts(&mut m, n);
            Try::sorted(m)
        };
        let google = of(Played::google(), 20);
        let kinds = kinds_of(&google);
        use Kind::*;
        assert_eq!(kinds[..10], [Main, Promotions, Social, Social, Promotions, Social, Updates, Promotions, Updates, Updates]);
        // How many are unread is asked as well, a moment later.
        assert_eq!(said(&google, ":* X-GM-RAW"), 3);
        assert_eq!(kinds_of(&of(Played::plain(), 20)), kinds);
        // At Google, but nothing was sorted there, or it does not know the question.
        let mut m = Played::google();
        all_sorts(&mut m, 20);
        m.folders[0].2.iter_mut().for_each(|x| x.category = None);
        assert_eq!(kinds_of(&Try::sorted(m)), kinds);
        let mut m = Played { trips: Some("UID SEARCH"), always: true, ..Played::google() };
        all_sorts(&mut m, 20);
        let t = Try::sorted(m);
        assert_eq!(kinds_of(&t), kinds);
        t.watch.refresh();
        kinds_of(&t);
        assert_eq!((said(&t, "SEARCH"), said(&t, "LOGIN")), (3, 1), "it was asked again, or connected again");
        // Thousands of them: only the last ones are asked about.
        let t = of(Played::google(), 5000);
        assert_eq!(kinds_of(&t).len(), 50);
        assert_eq!(said(&t, "UID SEARCH 4951:*"), 3);
    }
    #[test]
    fn what_comes_is_sorted_and_its_code_waits_for_nothing() {
        let mut m = Played::google();
        all_sorts(&mut m, 10);
        let t = Try::sorted(m);
        kinds_of(&t);
        let put = |code: &str, category: &'static str| {
            let mut m = t.played.lock().unwrap();
            let uid = m.put("Acme <news@acme.example>", "Bienvenue", NOW, false, &played::code_mail(code, 2000));
            m.sorted(category);
            uid
        };
        let uid = put("771200", "promotions");
        let mut order = vec![];
        while !order.contains(&"kind") {
            match t.heard.recv_timeout(Duration::from_secs(5)).expect("nothing was said") {
                Event::Code(u, c, _) if u == uid && c == "771200" => order.push("code"),
                Event::News(Action::New(h)) if h.uid == uid && h.waits => order.push("new"),
                Event::News(Action::Kinds(k)) => {
                    assert_eq!(k, [(uid, Some(Kind::Promotions))]);
                    order.push("kind");
                }
                _ => {}
            }
        }
        assert_eq!(order, ["new", "code", "kind"]);
        // Somebody puts it elsewhere, and later looks at the inbox here. Nothing is fetched for that.
        t.played.lock().unwrap().folders[0].2.last_mut().unwrap().category = None;
        let fetched = said(&t, "FETCH");
        t.watch.sort_again();
        let kinds = t.news(|a| if let Action::Kinds(k) = a { Some(k) } else { None });
        assert_eq!((kinds.len(), kinds.last().copied()), (11, Some((uid, Some(Kind::Main)))));
        assert_eq!(said(&t, "FETCH"), fetched);
        // The line breaks right when it is asked how one is sorted. The next one says it.
        t.played.lock().unwrap().drops = Some("UID SEARCH");
        put("771201", "updates");
        assert_eq!(kinds_of(&t).last(), Some(&Kind::Updates));
        assert_eq!(said(&t, "LOGIN"), 2);
    }
    /// The one that only asks sorts what it finds, and the other one hears of it long after that.
    #[test]
    fn what_is_found_by_asking_is_sorted_too() {
        let mut m = Played { late: Duration::from_secs(20), ..Played::google() };
        all_sorts(&mut m, 10);
        let t = Try::sorted(m);
        kinds_of(&t);
        t.watch.pace(Some(Duration::from_millis(300)));
        std::thread::sleep(Duration::from_millis(900));
        let before = said(&t, "SEARCH");
        let uid = {
            let mut m = t.played.lock().unwrap();
            let uid = m.put("Acme <a@acme.example>", "Bonjour", NOW, false, "\r\nBonjour\r\n");
            m.sorted("social");
            uid
        };
        assert_eq!(t.news(|a| if let Action::Kinds(k) = a { Some(k) } else { None }), [(uid, Some(Kind::Social))]);
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(said(&t, "SEARCH") - before, 3, "it asks how things are sorted when nothing has come");
    }
    #[test]
    fn sorting_can_begin_and_end_while_it_runs() {
        let mut m = Played::plain();
        all_sorts(&mut m, 10);
        m.able = "IMAP4rev1 IDLE";
        let t = Try::with(m, 0, 1 << 20, false);
        assert!(kinds_of(&t).iter().all(|k| *k == Kind::Main));
        assert_eq!(said(&t, "LIST-UNSUBSCRIBE"), 0, "more is asked for than is needed");
        t.watch.sort(true);
        assert_eq!(kinds_of(&t)[1], Kind::Promotions);
        t.watch.sort(false);
        t.watch.refresh();
        assert!(kinds_of(&t).iter().all(|k| *k == Kind::Main));
        assert_eq!((said(&t, "LIST-UNSUBSCRIBE"), said(&t, "LOGIN")), (1, 1));
    }
    #[test]
    fn spam_is_only_looked_at_when_somebody_asks() {
        for mut m in [Played::google(), Played::plain()] {
            morning(&mut m);
            let uid = m.put("Prix <gagnez@prix.example>", "Vous avez gagné", NOW, false, "\r\nhttps://prix.example\r\n");
            m.as_junk();
            let junk = m.folders.len() - 1;
            let series = 7 + junk as u32;
            let t = Try::sorted(m);
            assert_eq!(kinds_of(&t).len(), 4);
            assert!(said(&t, "Spam") + said(&t, "Junk") == 0);
            t.watch.order(0, Order::Junk);
            let heads = t.news(|a| if let Action::Junk(s, h) = a { (s == series).then_some(h) } else { None });
            assert_eq!(heads.iter().map(|h| (h.uid, h.kind)).collect::<Vec<_>>(), [(uid, Kind::Junk)]);
            t.watch.order(0, Order::OpenJunk(series, uid));
            t.news(|a| if let Action::JunkLetter(u, _) = a { (u == uid).then_some(()) } else { None });
            assert!(!t.played.lock().unwrap().folders[junk].2[0].seen, "looking has marked it");
            // What comes to the inbox while the other folder is open is not lost.
            t.watch.order(0, Order::NotJunk(series, uid));
            t.played.lock().unwrap().put("Bob <b@exemple.fr>", "Pendant ce temps", NOW, false, "\r\nBonjour\r\n");
            assert_eq!(t.news(|a| matches!(a, Action::Done(_) | Action::Failed(_)).then_some(a)), Action::Done(Order::NotJunk(series, uid)));
            t.watch.refresh();
            let mut subjects: Vec<String> = vec![];
            while !["Pendant ce temps", "Vous avez gagné"].iter().all(|s| subjects.iter().any(|x| x == s)) {
                subjects.extend(t.news(|a| match a {
                    Action::New(h) => Some(vec![h.subject]),
                    Action::List(_, h) => Some(h.into_iter().map(|h| h.subject).collect()),
                    _ => None,
                }));
            }
            assert!(t.uids(junk).is_empty() && t.uids(0).len() == 6);
            // The line breaks while the folder is open. Whoever waits is told, and the inbox is there again.
            t.played.lock().unwrap().drops = Some("EXAMINE");
            t.watch.order(0, Order::Junk);
            assert_eq!(t.news(|a| matches!(a, Action::Failed(_)).then_some(a)), Action::Failed(Order::Junk));
            assert_eq!(kinds_of(&t).len(), 6);
        }
    }
    /// What the list has after all that is told, as the panel does it.
    #[derive(Default)]
    struct Told {
        heads: std::collections::BTreeMap<u32, Kind>,
        keep: Vec<u32>,
        unread: Option<[u32; 4]>,
        /// How often a mail came that was there already.
        twice: usize,
    }
    impl Told {
        /// Until there is no more to come of this sort. Returns how long the list took, and what had been said and sent by then.
        fn until(&mut self, t: &Try, kind: Kind) -> (Duration, usize, usize) {
            let begun = Instant::now();
            let mut list = Default::default();
            loop {
                let done = t.news(|a| {
                    Some(match a {
                        Action::Keep(uids) => (Some(uids), None, None, None),
                        Action::List(_, h) => (None, Some((true, h)), None, None),
                        Action::Older(h) => (None, Some((false, h)), None, None),
                        Action::New(h) => (None, Some((false, vec![h])), None, None),
                        Action::Drop(uids) => (None, None, Some(uids), None),
                        Action::Gone(uid) => (None, None, Some(vec![uid]), None),
                        Action::Unread(n) => (None, None, None, Some(Err(n))),
                        Action::Full(k) => (None, None, None, Some(Ok(k))),
                        _ => return None,
                    })
                });
                if let Some(uids) = done.0 {
                    self.keep = uids;
                }
                if let Some((anew, heads)) = done.1 {
                    if anew {
                        let keep = std::mem::take(&mut self.keep);
                        self.heads.retain(|uid, _| keep.contains(uid));
                        let m = t.played.lock().unwrap();
                        list = (begun.elapsed(), m.said.len(), m.sent);
                    }
                    self.twice += heads.iter().filter(|h| self.heads.insert(h.uid, h.kind).is_some()).count();
                }
                done.2.into_iter().flatten().for_each(|uid| _ = self.heads.remove(&uid));
                match done.3 {
                    Some(Err(n)) => self.unread = Some(n),
                    Some(Ok(k)) if k == kind => return list,
                    _ => {}
                }
            }
        }
        fn of(&self, kind: Kind) -> usize {
            self.heads.values().filter(|k| **k == kind).count()
        }
    }
    fn shops(mut m: Played) -> Played {
        mostly_shops(&mut m, 2000);
        m
    }
    fn plain() -> Played {
        Played { able: "IMAP4rev1 IDLE MOVE", ..Played::plain() }
    }
    #[test]
    fn there_are_main_ones_also_where_nearly_all_is_advertising() {
        for (name, m, main, most) in [("google", shops(Played::google()), 50, 13), ("others", shops(plain()), 30, 11)] {
            let google = name == "google";
            // On a line as to a server on the net.
            let t = Try::with(m, 40, 2000, true);
            let mut told = Told::default();
            let (first, said, sent) = told.until(&t, Kind::Main);
            std::thread::sleep(Duration::from_millis(200));
            let end = |t: &Try| {
                let m = t.played.lock().unwrap();
                (m.said.len(), m.sent)
            };
            let all = end(&t);
            println!(
                "{name}: the list after {first:.0?}, {said} commands, {sent} bytes; then {} main ones, {} in all, after {} commands, {} bytes",
                told.of(Kind::Main),
                told.heads.len(),
                all.0,
                all.1
            );
            assert_eq!((told.of(Kind::Main), told.twice), (main, 0));
            assert!(told.of(Kind::Promotions) <= 60 && all.0 - said <= most, "{all:?} {said}");
            assert_eq!(
                told.unread,
                google.then_some([66, 600, 0, 0].map(|_| 0)).map(|_| {
                    let m = t.played.lock().unwrap();
                    let n = |c: Option<&str>| m.folders[0].2.iter().filter(|x| !x.seen && x.category == c).count() as u32;
                    [n(None), n(Some("promotions")), 0, 0]
                })
            );
            // Another sort comes when somebody opens it, and only once.
            t.watch.more(Kind::Promotions);
            t.watch.more(Kind::Promotions);
            told.until(&t, Kind::Promotions);
            assert!((50..=60).contains(&told.of(Kind::Promotions)), "{}", told.of(Kind::Promotions));
            std::thread::sleep(Duration::from_millis(300));
            let rest = end(&t);
            std::thread::sleep(Duration::from_millis(600));
            assert_eq!(end(&t), rest, "it goes on when nothing happens");
            // Asking for news fetches nothing again that is known.
            t.watch.refresh();
            told.until(&t, Kind::Main);
            assert_eq!(told.of(Kind::Main), main);
            assert!(t.played.lock().unwrap().said[rest.0..].iter().filter(|s| s.contains("BODY")).count() == 1);
        }
    }
    #[test]
    fn a_code_does_not_wait_for_what_lies_further_back() {
        // It comes with the first step back, the worst moment there is. What counts is what is said and sent before it is here, and how long
        // that takes on a slow line is worked out: a clock would only tell how busy this computer is.
        const TRIP: usize = 60;
        const RATE: usize = 200;
        for (m, step) in [(shops(Played::google()), "UID SEARCH 1001:* X-GM-RAW \"-"), (shops(plain()), "FETCH 1901:1950")] {
            let m = Played { brings: Some((step, played::code_mail("482913", 2000))), ..m };
            let uid = m.next;
            let t = Try::with(m, TRIP as u64, RATE, true);
            assert_eq!(t.hear(|e| if let Event::Code(n, code, _) = e { Some((n, code)) } else { None }), (uid, "482913".into()));
            let m = t.played.lock().unwrap();
            let from = m.said.iter().position(|s| s.starts_with(step)).unwrap();
            let to = from + m.said[from..].iter().position(|s| s.starts_with(&format!("UID FETCH {uid}:"))).unwrap();
            let bytes = m.before.get(to + 1).unwrap_or(&m.sent) - m.before[from];
            let ms = (to + 1 - from) * TRIP + bytes / RATE;
            println!("a code while the list goes back: {} questions, {bytes} bytes, {ms} ms", to + 1 - from);
            assert!(ms < 1200, "{ms} ms: {:#?}", &m.said[from..=to]);
        }
    }
    #[test]
    fn going_back_where_the_server_does_not_help() {
        // The tabs are switched off: nothing has a category. Or it does not know the question for the main ones.
        for off in [true, false] {
            let mut m = Played { poor: true, ..shops(Played::google()) };
            if off {
                m.folders[0].2.iter_mut().for_each(|m| m.category = None);
            }
            let t = Try::sorted(m);
            let mut told = Told::default();
            told.until(&t, Kind::Main);
            assert_eq!((told.of(Kind::Main), told.of(Kind::Promotions), told.twice), (30, 60, 0), "{off}");
        }
        // Two at once do not get into each other's way.
        let (a, b) = (Try::sorted(shops(Played::google())), Try::sorted(shops(plain())));
        let mut told = [Told::default(), Told::default()];
        told[0].until(&a, Kind::Main);
        told[1].until(&b, Kind::Main);
        assert_eq!(told.map(|t| t.of(Kind::Main)), [50, 30]);
    }
    #[test]
    fn the_line_goes_while_the_list_goes_back() {
        // Each time in the middle of another step. What was there stays, and nothing of it is fetched twice.
        let google = ["UID SEARCH 1001:* X-GM-RAW \"-", "UID SEARCH RETURN", "UID FETCH"].map(|d| (d, true));
        let others = ["FETCH 1901:1950", "FETCH 1801:1850"].map(|d| (d, false));
        for (drops, of) in google.into_iter().chain(others) {
            let m = Played { drops: Some(drops), ..shops(if of { Played::google() } else { plain() }) };
            let t = Try::sorted(m);
            let mut told = Told::default();
            told.until(&t, Kind::Main);
            let m = t.played.lock().unwrap();
            assert!(m.drops.is_none() && m.said.iter().filter(|s| *s == "LOGIN").count() >= 2, "{drops}");
            assert_eq!(told.of(Kind::Main), if of { 50 } else { 30 }, "{drops}");
            let twice = m.said.iter().filter(|s| s.starts_with("FETCH 1901:1950")).count();
            assert!(of || twice == if drops.contains("1901") { 2 } else { 1 }, "{:?}", m.said);
        }
    }
    /// What sorting adds to a connection: the words that are said, and the bytes that come.
    #[test]
    fn what_sorting_costs() {
        let further =
            |s: &str| s.contains("RAW \"-") || s.contains("COUNT") || s.ends_with("(UID FLAGS)") || s.starts_with("UID FETCH") && s.contains("HEADER") || s.starts_with("FETCH") && !s.contains(":*");
        let go = |google: bool, sorts: bool| {
            let mut m = if google { Played::google() } else { Played { able: "IMAP4rev1 IDLE MOVE", ..Played::plain() } };
            all_sorts(&mut m, 2000);
            let t = Try::with(m, 0, 1 << 20, sorts);
            kinds_of(&t);
            std::thread::sleep(Duration::from_millis(150));
            let at = |t: &Try| {
                let m = t.played.lock().unwrap();
                // What lies further back is measured above.
                (m.said.iter().filter(|s| !further(s)).count(), m.sent)
            };
            let begun = at(&t);
            t.watch.refresh();
            kinds_of(&t);
            std::thread::sleep(Duration::from_millis(150));
            let again = at(&t);
            t.played.lock().unwrap().put("Bob <b@exemple.fr>", "Salut", NOW, false, "\r\nBonjour\r\n");
            t.news(|a| matches!(a, Action::New(_)).then_some(()));
            std::thread::sleep(Duration::from_millis(150));
            let new = at(&t);
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(at(&t), new, "it goes on when nothing happens");
            println!("google {google:<5} sorted {sorts:<5} connecting {begun:?}, refresh {:?}, one new mail {:?}", (again.0 - begun.0, again.1 - begun.1), (new.0 - again.0, new.1 - again.1));
            (begun, again, new)
        };
        for google in [true, false] {
            let (without, with) = (go(google, false), go(google, true));
            let more = if google { 3 } else { 0 };
            assert_eq!(with.0 .0 - without.0 .0, more);
            assert_eq!(with.1 .0 - without.1 .0, 2 * more);
            assert_eq!(with.2 .0 - without.2 .0, 3 * more);
            assert!(with.0 .1 - without.0 .1 < 180 * 1024, "{}", with.0 .1 - without.0 .1);
        }
    }

    #[test]
    fn a_refusal_says_why() {
        let status = |why| {
            let t = Try::new(Played { refuses: Some(why), ..Played::google() });
            let s = t.hear(|e| if let Event::State(s) = e { Some(s) } else { None });
            // Nobody knocks again with a password that was refused.
            assert!(t.heard.recv_timeout(Duration::from_millis(100)).is_err());
            assert_eq!(t.played.lock().unwrap().said, ["LOGIN"]);
            s
        };
        assert!(status("[AUTHENTICATIONFAILED] Invalid credentials (Failure)") == Status::Rejected);
        assert!(status("[ALERT] Application-specific password required: https://support.google.com/accounts/answer/185833 (Failure)") == Status::AppPassword);
        assert!(status("[ALERT] Your account is not enabled for IMAP use. (Failure)") == Status::ImapOff);
    }

    #[test]
    fn nobody_waits_for_a_box_that_was_given_up() {
        let t = Try::new(Played { refuses: Some("Invalid credentials"), ..Played::google() });
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s) } else { None }) == Status::Rejected);
        let order = Order::Open(1);
        assert!(!t.watch.order(7, order) || t.news(Some) == Action::Failed(order));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!t.watch.order(7, order));
    }
    #[test]
    fn a_server_that_stumbles_is_asked_again() {
        // It cannot fetch what is new. The mailbox stays, and the next message brings both.
        let t = Try::new(Played::google());
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        let put = |s: &str| t.played.lock().unwrap().put("Bob <b@exemple.fr>", s, "27-Dec-2026 11:00:00 +0100", false, "\r\nBonjour\r\n");
        t.played.lock().unwrap().trips = Some("UID FETCH");
        put("Un");
        std::thread::sleep(Duration::from_millis(400));
        assert!(t.played.lock().unwrap().trips.is_none());
        put("Deux");
        let next = || {
            t.hear(|e| match e {
                Event::News(Action::New(h)) => Some(h.subject),
                Event::State(_) => panic!("it was given up"),
                _ => None,
            })
        };
        assert_eq!((next(), next()), ("Un".into(), "Deux".into()));
        // It does not open the inbox today. That is no reason never to try again.
        let t = Try::new(Played { trips: Some("EXAMINE"), ..Played::google() });
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s) } else { None }) == Status::Offline);
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s) } else { None }) == Status::Connected);
    }
    #[test]
    fn what_there_is_now_is_told_when_asked() {
        let fresh = |t: &Try| {
            let mut list = 0;
            loop {
                match t.heard.recv_timeout(Duration::from_secs(10)).expect("nothing was said") {
                    Event::News(Action::List(_, h)) => list = h.len(),
                    Event::News(Action::Fresh) => return list,
                    Event::State(s) if s != Status::Connected => panic!("it was given up"),
                    _ => {}
                }
            }
        };
        let count = |t: &Try, what: &str| t.played.lock().unwrap().said.iter().filter(|s| s.starts_with(what)).count();
        for m in [Played::google(), Played::plain()] {
            let t = Try::new(m);
            t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
            // However often somebody asks: one line, and hardly more to do than for once.
            (0..50).for_each(|_| assert!(t.watch.refresh()));
            assert_eq!(fresh(&t), 4);
            std::thread::sleep(Duration::from_millis(300));
            assert!(count(&t, "NOOP") <= 5 && count(&t, "LOGIN") == 1, "{}", count(&t, "NOOP"));
        }
        // The line is lost while somebody asks. They hear nothing of it, only what there is.
        let t = Try::new(Played::google());
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        t.played.lock().unwrap().trips = Some("NOOP");
        t.watch.refresh();
        assert_eq!((fresh(&t), count(&t, "LOGIN")), (4, 2));
        // It is down already, and would have rested for a while.
        let t = Try::new(Played { trips: Some("EXAMINE"), ..Played::google() });
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s) } else { None }) == Status::Offline);
        let start = Instant::now();
        t.watch.refresh();
        assert_eq!(fresh(&t), 4);
        assert!(start.elapsed() < Duration::from_secs(4));
    }
    #[test]
    fn nobody_knocks_again_and_again() {
        // The server lets everybody in and never has an answer to what is asked then.
        let t = Try::new(Played { trips: Some("NOOP"), ..Played::google() });
        t.news(|a| if let Action::List(..) = a { Some(()) } else { None });
        t.played.lock().unwrap().always = true;
        t.watch.refresh();
        std::thread::sleep(Duration::from_millis(600));
        t.watch.refresh();
        assert!(t.hear(|e| if let Event::State(s) = e { (s != Status::Connected).then_some(s) } else { None }) == Status::Offline);
        assert!(t.played.lock().unwrap().said.iter().filter(|s| *s == "LOGIN").count() <= 3);
        // With a wrong password nobody comes back at all.
        let t = Try::new(Played { refuses: Some("Invalid credentials"), ..Played::google() });
        assert!(t.hear(|e| if let Event::State(s) = e { Some(s) } else { None }) == Status::Rejected);
        std::thread::sleep(Duration::from_millis(100));
        assert!(!t.watch.refresh());
        assert_eq!(t.played.lock().unwrap().said, ["LOGIN"]);
    }
    #[test]
    fn a_server_that_says_nothing_is_left() {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = door.local_addr().unwrap().to_string();
        let (to, done) = channel();
        util::thread("silent", move || {
            let s = Socket::connect(&at).unwrap_or_else(|_| panic!("the door is open"));
            // It never begins with the encryption that was agreed on.
            to.send(s.upgrade().is_err()).unwrap();
        });
        let _guest = door.accept().unwrap();
        assert_eq!(done.recv_timeout(Duration::from_secs(8)), Ok(true));
    }

    #[test]
    #[ignore = "asks the name server of this PC about public names"]
    fn who_takes_the_mail_of_a_domain() {
        assert_eq!(mail::behind(&exchanges("python.org").unwrap()), None);
        assert_eq!(mail::behind(&exchanges("google.com").unwrap()), Some("imap.gmail.com"));
        assert_eq!(exchanges("nobody.invalid"), Some(vec![]));
    }

    #[test]
    fn letters_of_russia_china_and_japan() {
        use smooth_core::letter::{Block, Letter};
        smooth_core::letter::READER.get_or_init(|| util::code_page);
        let of = |charset: &str, bytes: &[u8]| {
            let head = format!("Subject: x\r\nContent-Type: text/plain; charset=\"{charset}\"\r\n\r\n");
            let l = Letter::read(&[head.as_bytes(), bytes].concat());
            (l.blocks.into_iter().map(|b| if let Block::Text(t) = b { t } else { String::new() }).collect::<String>(), l.code)
        };
        assert_eq!(of("windows-1251", b"\xca\xee\xe4 \xef\xee\xe4\xf2\xe2\xe5\xf0\xe6\xe4\xe5\xed\xe8\xff: 482913"), ("Код подтверждения: 482913".into(), Some("482913".into())));
        assert_eq!(of("KOI8-R", b"\xf0\xd2\xc9\xd7\xc5\xd4").0, "Привет");
        assert_eq!(of("gb2312", b"\xd1\xe9\xd6\xa4\xc2\xeb\xa3\xba482913"), ("验证码：482913".into(), Some("482913".into())));
        assert_eq!(of("Shift_JIS", b"\x82\xb1\x82\xf1").0, "こん");
        assert_eq!(of("iso-2022-jp", b"\x1b$B$3$s\x1b(B").0, "こん");
        assert_eq!(of("euc-kr", b"\xb0\xa1").0, "가");
        assert_eq!(of("big5", b"\xa4\xa4").0, "中");
        assert_eq!(of("x-unheard-of", "é".as_bytes()).0, "é");
        let head = smooth_core::letter::Head::read(1, 0, false, b"Subject: =?gb2312?B?0enWpMI=?= =?gb2312?B?6w==?=\r\n\r\n");
        assert_eq!(head.subject, "验证码");
    }
    #[test]
    #[ignore = "connects to Google's public IMAP greeting without logging in"]
    fn public_greeting() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let socket = Socket::connect("imap.gmail.com").ok().expect("TLS handshake");
        let (wake, input) = channel();
        for (command, expected) in [("", "* OK"), ("C CAPABILITY\r\n", "C OK"), ("Z LOGOUT\r\n", "Z OK")] {
            if !command.is_empty() {
                assert!(socket.write(command).is_ok());
            }
            let mut reply = Vec::new();
            while !String::from_utf8_lossy(&reply).lines().any(|line| line.starts_with(expected)) {
                assert!(socket.read(wake.clone(), 1).is_ok());
                let Ok(Wake::Data(_, bytes)) = input.recv_timeout(Duration::from_secs(15)) else { panic!("timeout") };
                assert!(!bytes.is_empty() && reply.len() < 16384);
                reply.extend(bytes);
            }
        }
    }
}
