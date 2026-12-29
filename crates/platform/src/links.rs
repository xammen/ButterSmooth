// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The VPNs that are set up in Windows, the connection it shares, and all of its radios at once. What is decided about them is in
//! `core/links.rs`.
//!
//! Windows says when something changes, so nothing is asked in between; what it does not say, how many share the connection,
//! is read when somebody looks. Reading neither searches by radio nor asks for the place.
//!
//! The calls for the VPNs and for sharing after fursonek/smooth#914, by fursonek, and #706, by Aporis.
use crate::Post;
use smooth_core::links::*;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::*;
use windows::Devices::Radios::*;
use windows::Networking::Connectivity::*;
use windows::Networking::NetworkOperators::*;
use windows::Networking::Vpn::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::Rras::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;

pub const VPN_PAGE: &str = "ms-settings:network-vpn";
pub const SHARE_PAGE: &str = "ms-settings:network-mobilehotspot";
pub const FLIGHT_PAGE: &str = "ms-settings:network-airplanemode";

#[derive(Clone, Debug)]
pub enum Cmd {
    /// Somebody is looking.
    Look,
    /// Windows says something is not as it was.
    Changed,
    Vpn(String, bool),
    Share(bool),
    /// Switch all radios off, or those on again that were.
    Silent(bool),
    /// Somebody wants to see the password of the shared connection.
    Key,
    Done(Done),
}
/// How something went that took a while.
#[derive(Clone, Debug)]
pub enum Done {
    /// Which of the attempts it was.
    Vpn(String, u32, std::result::Result<(), Trouble>),
    Share(bool, std::result::Result<(), Refusal>),
    /// The ones that were switched, and whether that was all of them.
    Silent(bool, Vec<String>, bool),
}
pub enum Event {
    State(Links),
    Key(Option<String>),
}

/// What can take long and is done aside.
type Ask = Box<dyn FnOnce(&dyn System) -> Done + Send>;
/// Whoever is asked: Windows, or somebody who stands in for it.
pub trait System: Send + Sync + 'static {
    fn vpns(&self) -> Vec<(String, Phase)>;
    /// Can take long: somebody may have to approve it on a phone.
    fn dial(&self, name: &str, on: bool) -> std::result::Result<(), Trouble>;
    /// `None` when it cannot be shared from here.
    fn share(&self) -> Option<Share>;
    fn set_share(&self, on: bool) -> std::result::Result<(), Refusal>;
    fn key(&self) -> Option<String>;
    fn radios(&self) -> Vec<(String, bool)>;
    fn set_radio(&self, name: &str, on: bool) -> bool;
    fn flight(&self) -> bool;
    /// What has been switched off by us, through a restart.
    fn rest(&self) -> Rest;
    fn keep(&self, r: &Rest);
}

struct Windows;
fn profiles() -> Result<(VpnManagementAgent, Vec<IVpnProfile>)> {
    let a = VpnManagementAgent::new()?;
    let all = a.GetProfilesAsync()?.join()?.into_iter().collect();
    Ok((a, all))
}
fn phase(s: VpnManagementConnectionStatus) -> Phase {
    match s {
        VpnManagementConnectionStatus::Connected => Phase::On,
        VpnManagementConnectionStatus::Connecting => Phase::Coming,
        VpnManagementConnectionStatus::Disconnecting => Phase::Leaving,
        _ => Phase::Off,
    }
}
fn trouble(s: VpnManagementErrorStatus) -> std::result::Result<(), Trouble> {
    use VpnManagementErrorStatus as E;
    match s {
        E::Ok | E::AlreadyConnected | E::AlreadyDisconnecting => Ok(()),
        E::GeneralAuthenticationFailure | E::EapFailure | E::SmartCardFailure | E::CertificateFailure | E::UserNamePassword => Err(Trouble::Ask),
        E::NoConnection => Err(Trouble::Offline),
        E::ServerConnection | E::DnsNotResolvable | E::InvalidIP => Err(Trouble::NoAnswer),
        _ => Err(Trouble::Other),
    }
}
fn refusal(s: TetheringOperationStatus, on: bool) -> std::result::Result<(), Refusal> {
    use TetheringOperationStatus as E;
    match s {
        E::Success => Ok(()),
        E::AlreadyOn if on => Ok(()),
        E::WiFiDeviceOff | E::RadioRestriction => Err(Refusal::WifiOff),
        E::NetworkLimitedConnectivity | E::MobileBroadbandDeviceOff => Err(Refusal::Offline),
        _ => Err(Refusal::Other),
    }
}
/// The connection that is in use, if Windows can share it here.
fn sharing() -> Option<NetworkOperatorTetheringManager> {
    let p = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let can = NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&p).ok()? == TetheringCapability::Enabled;
    can.then(|| NetworkOperatorTetheringManager::CreateFromConnectionProfile(&p).ok())?
}
fn radios() -> Vec<Radio> {
    Radio::GetRadiosAsync().and_then(|a| a.join()).map_or(vec![], |all| all.into_iter().collect())
}
/// Two adapters can have one name, but not of one kind.
fn name_of(r: &Radio) -> Option<String> {
    Some(format!("{} {}", r.Kind().ok()?.0, r.Name().ok()?))
}
/// Where Windows keeps its airplane mode. No function tells it, and none switches it.
const FLIGHT: &str = r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState";

impl System for Windows {
    fn vpns(&self) -> Vec<(String, Phase)> {
        let one = |p: &IVpnProfile| {
            // Those of apps from the Store have a type of their own.
            let state = p.cast::<VpnNativeProfile>().and_then(|p| p.ConnectionStatus()).or_else(|_| p.cast::<VpnPlugInProfile>()?.ConnectionStatus());
            Some((p.ProfileName().ok()?.to_string(), state.map_or(Phase::Off, phase)))
        };
        profiles().map_or(vec![], |(_, all)| all.iter().filter_map(one).collect())
    }
    fn dial(&self, name: &str, on: bool) -> std::result::Result<(), Trouble> {
        if crate::util::guest() {
            return Err(Trouble::Other);
        }
        let ask = || {
            let (a, all) = profiles()?;
            let p = all.into_iter().find(|p| p.ProfileName().is_ok_and(|n| n == name)).ok_or_else(Error::empty)?;
            if on { a.ConnectProfileAsync(&p) } else { a.DisconnectProfileAsync(&p) }?.join()
        };
        ask().map_or(Err(Trouble::Other), trouble)
    }
    fn share(&self) -> Option<Share> {
        let m = sharing()?;
        let phase = match m.TetheringOperationalState().ok()? {
            TetheringOperationalState::On => Phase::On,
            TetheringOperationalState::InTransition => Phase::Coming,
            _ => Phase::Off,
        };
        let name = m.GetCurrentAccessPointConfiguration().and_then(|c| c.Ssid()).map(|s| s.to_string()).unwrap_or_default();
        Some(Share { phase, name, guests: m.ClientCount().unwrap_or(0), trouble: None })
    }
    fn set_share(&self, on: bool) -> std::result::Result<(), Refusal> {
        if crate::util::guest() {
            return Err(Refusal::Other);
        }
        let m = sharing().ok_or(Refusal::Offline)?;
        let ask = || if on { m.StartTetheringAsync() } else { m.StopTetheringAsync() }?.join()?.Status();
        ask().map_or(Err(Refusal::Other), |s| refusal(s, on))
    }
    fn key(&self) -> Option<String> {
        Some(sharing()?.GetCurrentAccessPointConfiguration().ok()?.Passphrase().ok()?.to_string())
    }
    fn radios(&self) -> Vec<(String, bool)> {
        radios().iter().filter_map(|r| Some((name_of(r)?, r.State().ok()? == RadioState::On))).collect()
    }
    fn set_radio(&self, name: &str, on: bool) -> bool {
        if crate::util::guest() {
            return false;
        }
        let _ = Radio::RequestAccessAsync().and_then(|a| a.join());
        let Some(r) = radios().into_iter().find(|r| name_of(r).is_some_and(|n| n == name)) else { return false };
        r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join()).is_ok_and(|s| s == RadioAccessStatus::Allowed)
    }
    fn flight(&self) -> bool {
        crate::util::reg_u32(HKEY_LOCAL_MACHINE, FLIGHT, "") == Some(1)
    }
    fn rest(&self) -> Rest {
        Rest::read(&std::fs::read_to_string(file()).unwrap_or_default())
    }
    fn keep(&self, r: &Rest) {
        if *r == Rest::default() {
            let _ = std::fs::remove_file(file());
        } else {
            let _ = std::fs::write(file(), r.write());
        }
    }
}
fn file() -> std::path::PathBuf {
    crate::util::data_dir().join("radios-off.txt")
}

/// The airplane mode, which a key of a laptop switches as well, and VPNs that come and go: two signs, and one thread that sleeps
/// until there is one.
fn hear(tx: Sender<Cmd>) {
    crate::util::thread("links heard", move || unsafe {
        let (Ok(flight), Ok(vpn)) = (CreateEventW(None, false, false, None), CreateEventW(None, false, false, None)) else { return };
        let mut key = HKEY::default();
        let has = RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(FLIGHT), None, KEY_NOTIFY, &mut key).is_ok();
        // It counts once.
        let again = || has && RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(flight), true).is_ok();
        let any = HRASCONN(INVALID_HANDLE_VALUE.0 as _);
        let ras = RasConnectionNotificationW(any, vpn, RASCN_Connection | RASCN_Disconnection) == 0;
        if !again() && !ras {
            return;
        }
        loop {
            let n = WaitForMultipleObjects(&[flight, vpn], false, INFINITE);
            if n == WAIT_FAILED || tx.send(Cmd::Changed).is_err() {
                return;
            }
            if n == WAIT_OBJECT_0 {
                again();
            }
        }
    });
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("links", move || {
        let send = own.clone();
        let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = send.send(Cmd::Changed);
            Ok(())
        }));
        for r in radios() {
            let send = own.clone();
            let _ = r.StateChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                let _ = send.send(Cmd::Changed);
                Ok(())
            }));
            // Keep it: the event dies with the object.
            std::mem::forget(r);
        }
        hear(own.clone());
        serve(Arc::new(Windows), own, rx, post);
    });
    tx
}

/// What was asked for and is not there yet.
#[derive(Default)]
struct Asked {
    vpns: HashMap<String, (u32, bool)>,
    count: u32,
    failed: HashMap<String, Trouble>,
    share: Option<bool>,
    refused: Option<Refusal>,
    silent: bool,
    air: bool,
    /// Once it could be shared it can be, also while there is nothing to share.
    able: Option<Share>,
}
impl Asked {
    fn read(&mut self, s: &dyn System, rest: &mut Rest) -> Links {
        let vpns = s.vpns().into_iter().map(|(name, now)| {
            let phase = match self.vpns.get(&name) {
                Some((_, true)) => Phase::Coming,
                Some((_, false)) => Phase::Leaving,
                None => now,
            };
            if phase == Phase::On {
                self.failed.remove(&name);
            }
            Vpn { phase, trouble: self.failed.get(&name).copied(), name }
        });
        let vpns = vpns.collect();
        let mut share = s.share().or_else(|| self.able.clone().map(|a| Share { phase: Phase::Off, guests: 0, ..a }));
        if let Some(x) = &mut share {
            match self.share {
                Some(true) => x.phase = Phase::Coming,
                Some(false) => x.phase = Phase::Leaving,
                None => {}
            }
            if x.phase == Phase::On {
                self.refused = None;
            }
            self.able = Some(x.clone());
            x.trouble = self.refused;
        }
        let radios = s.radios();
        if !self.air {
            let was = rest.clone();
            rest.look(&radios);
            if *rest != was {
                s.keep(rest);
            }
        }
        Links { vpns, share, air: air(&radios, s.flight(), self.silent) }
    }
}

fn serve(s: Arc<dyn System>, own: Sender<Cmd>, rx: Receiver<Cmd>, post: Post<Event>) {
    let mut asked = Asked::default();
    let mut rest = s.rest();
    let mut last = None;
    let mut cmd = Cmd::Look;
    loop {
        // Windows says many things at once.
        if matches!(cmd, Cmd::Changed) {
            std::thread::sleep(Duration::from_millis(250));
        }
        for c in std::iter::once(cmd).chain(rx.try_iter()) {
            let aside = |f: Ask| {
                let (s, own) = (s.clone(), own.clone());
                crate::util::thread("links asked", move || {
                    let _ = own.send(Cmd::Done(f(&*s)));
                });
            };
            match c {
                Cmd::Look => {
                    asked.failed.clear();
                    (asked.refused, asked.silent) = (None, false);
                }
                Cmd::Changed => {}
                Cmd::Vpn(name, on) => {
                    asked.count += 1;
                    let n = asked.count;
                    asked.failed.remove(&name);
                    asked.vpns.insert(name.clone(), (n, on));
                    aside(Box::new(move |s| {
                        let done = s.dial(&name, on);
                        Done::Vpn(name, n, done)
                    }));
                }
                Cmd::Share(on) if asked.share.is_none() => {
                    (asked.share, asked.refused) = (Some(on), None);
                    aside(Box::new(move |s| Done::Share(on, s.set_share(on))));
                }
                Cmd::Silent(on) if !asked.air => {
                    (asked.air, asked.silent) = (true, false);
                    let which = rest.change(&s.radios(), on);
                    aside(Box::new(move |s| {
                        let n = which.len();
                        let done: Vec<String> = which.into_iter().filter(|r| s.set_radio(r, !on)).collect();
                        let all = done.len() == n;
                        Done::Silent(on, done, all)
                    }));
                }
                // One thing after the other: it is on its way already.
                Cmd::Share(_) | Cmd::Silent(_) => {}
                Cmd::Key => post(Event::Key(s.key())),
                // The answer to an attempt that was called off, or begun anew since, says nothing.
                Cmd::Done(Done::Vpn(name, n, how)) => {
                    if asked.vpns.get(&name).is_some_and(|a| a.0 == n) {
                        asked.vpns.remove(&name);
                        if let Err(t) = how {
                            asked.failed.insert(name, t);
                        }
                    }
                }
                Cmd::Done(Done::Share(_, how)) => (asked.share, asked.refused) = (None, how.err()),
                Cmd::Done(Done::Silent(on, done, all)) => {
                    (asked.air, asked.silent) = (false, !all);
                    if on {
                        rest.keep(done);
                        s.keep(&rest);
                    }
                }
            }
        }
        let now = asked.read(&*s, &mut rest);
        if last.as_ref() != Some(&now) {
            last = Some(now.clone());
            post(Event::State(now));
        }
        let Ok(c) = rx.recv() else { return };
        cmd = c;
    }
}

/// Everything read once, for the probe. The password only by its length.
pub fn now() -> (Links, Option<usize>) {
    let s = Windows;
    (Asked::default().read(&s, &mut Rest::default()), s.key().map(|k| k.chars().count()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A computer that does what it is told, or not.
    #[derive(Default)]
    struct Pretend {
        vpns: Mutex<Vec<(String, Phase)>>,
        /// What it says to the next attempt, once it is let go.
        says: Mutex<Option<Receiver<std::result::Result<(), Trouble>>>>,
        share: Mutex<Option<Share>>,
        no: Mutex<Option<Refusal>>,
        radios: Mutex<Vec<(String, bool)>>,
        stuck: Mutex<Option<String>>,
        rest: Mutex<Rest>,
    }
    impl System for Pretend {
        fn vpns(&self) -> Vec<(String, Phase)> {
            self.vpns.lock().unwrap().clone()
        }
        fn dial(&self, name: &str, on: bool) -> std::result::Result<(), Trouble> {
            if on {
                let wait = self.says.lock().unwrap().take();
                if let Some(w) = wait {
                    w.recv().unwrap_or(Err(Trouble::Other))?;
                }
            }
            self.vpns.lock().unwrap().iter_mut().filter(|v| v.0 == name).for_each(|v| v.1 = if on { Phase::On } else { Phase::Off });
            Ok(())
        }
        fn share(&self) -> Option<Share> {
            self.share.lock().unwrap().clone()
        }
        fn set_share(&self, on: bool) -> std::result::Result<(), Refusal> {
            if let Some(r) = *self.no.lock().unwrap() {
                return Err(r);
            }
            self.share.lock().unwrap().as_mut().unwrap().phase = if on { Phase::On } else { Phase::Off };
            Ok(())
        }
        fn key(&self) -> Option<String> {
            Some("butter 1234".into())
        }
        fn radios(&self) -> Vec<(String, bool)> {
            self.radios.lock().unwrap().clone()
        }
        fn set_radio(&self, name: &str, on: bool) -> bool {
            let free = self.stuck.lock().unwrap().as_deref() != Some(name);
            if free {
                self.radios.lock().unwrap().iter_mut().filter(|r| r.0 == name).for_each(|r| r.1 = on);
            }
            free
        }
        fn flight(&self) -> bool {
            false
        }
        fn rest(&self) -> Rest {
            self.rest.lock().unwrap().clone()
        }
        fn keep(&self, r: &Rest) {
            *self.rest.lock().unwrap() = r.clone();
        }
    }
    fn begin(s: &Arc<Pretend>) -> (Sender<Cmd>, Receiver<Event>) {
        let ((tx, rx), (say, heard)) = (channel(), channel());
        let say = Mutex::new(say);
        let (own, s) = (tx.clone(), s.clone());
        std::thread::spawn(move || {
            serve(
                s,
                own,
                rx,
                Arc::new(move |e| {
                    let _ = say.lock().unwrap().send(e);
                }),
            )
        });
        (tx, heard)
    }
    /// The first state that is as wanted.
    fn until(heard: &Receiver<Event>, what: &str, f: impl Fn(&Links) -> bool) -> Links {
        loop {
            match heard.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::State(l)) if f(&l) => return l,
                Ok(_) => {}
                Err(_) => panic!("never: {what}"),
            }
        }
    }

    #[test]
    fn a_vpn_connects_fails_and_is_called_off() {
        let s = Arc::new(Pretend::default());
        *s.vpns.lock().unwrap() = vec![("Office".into(), Phase::Off), ("Home".into(), Phase::Off)];
        let (to, heard) = begin(&s);
        until(&heard, "both", |l| l.vpns.len() == 2);

        let (answer, says) = channel();
        *s.says.lock().unwrap() = Some(says);
        to.send(Cmd::Vpn("Office".into(), true)).unwrap();
        let l = until(&heard, "on its way", |l| l.vpns[0].phase == Phase::Coming);
        assert!(l.vpns[1].phase == Phase::Off && l.vpns[0].on());
        answer.send(Err(Trouble::Ask)).unwrap();
        until(&heard, "it wants a password", |l| l.vpns[0].phase == Phase::Off && l.vpns[0].trouble == Some(Trouble::Ask));
        // Whoever comes back later is not told about it again.
        to.send(Cmd::Look).unwrap();
        until(&heard, "forgotten", |l| l.vpns[0].trouble.is_none());

        // Called off while it waits for somebody's phone. What it says about that later is of no interest.
        let (answer, says) = channel();
        *s.says.lock().unwrap() = Some(says);
        to.send(Cmd::Vpn("Office".into(), true)).unwrap();
        until(&heard, "on its way again", |l| l.vpns[0].phase == Phase::Coming);
        // It has to have begun waiting, or the other one would get its answer.
        (0..500).any(|_| {
            s.says.lock().unwrap().is_none() || {
                std::thread::sleep(Duration::from_millis(10));
                false
            }
        });
        to.send(Cmd::Vpn("Office".into(), false)).unwrap();
        until(&heard, "called off", |l| l.vpns[0].phase == Phase::Off);
        answer.send(Err(Trouble::NoAnswer)).unwrap();
        to.send(Cmd::Vpn("Home".into(), true)).unwrap();
        let l = until(&heard, "the other one", |l| l.vpns[1].phase == Phase::On);
        assert_eq!(l.vpns[0].trouble, None);
    }
    #[test]
    fn sharing_says_why_not() {
        let s = Arc::new(Pretend::default());
        *s.share.lock().unwrap() = Some(Share { name: "Desk".into(), ..Default::default() });
        *s.no.lock().unwrap() = Some(Refusal::WifiOff);
        let (to, heard) = begin(&s);
        to.send(Cmd::Share(true)).unwrap();
        until(&heard, "refused", |l| l.share.as_ref().is_some_and(|x| x.phase == Phase::Off && x.trouble == Some(Refusal::WifiOff)));
        *s.no.lock().unwrap() = None;
        to.send(Cmd::Share(true)).unwrap();
        until(&heard, "shared", |l| l.share.as_ref().is_some_and(|x| x.phase == Phase::On && x.trouble.is_none()));
        // The cable is pulled out: there is nothing to share, but this computer still can.
        *s.share.lock().unwrap() = None;
        to.send(Cmd::Changed).unwrap();
        until(&heard, "nothing to share", |l| l.share.as_ref().is_some_and(|x| x.phase == Phase::Off && x.name == "Desk"));
        // Its password comes only when it is asked for.
        assert!(!heard.try_iter().any(|e| matches!(e, Event::Key(_))));
        to.send(Cmd::Key).unwrap();
        assert!(matches!(heard.recv_timeout(Duration::from_secs(5)), Ok(Event::Key(Some(k))) if k == "butter 1234"));
    }
    #[test]
    fn a_computer_without_any_of_it_shows_nothing() {
        let (_to, heard) = begin(&Arc::new(Pretend::default()));
        assert_eq!(until(&heard, "nothing", |_| true), Links::default());
    }
    #[test]
    fn the_radios_come_back_as_they_were() {
        let s = Arc::new(Pretend::default());
        *s.radios.lock().unwrap() = vec![("Wi-Fi".into(), true), ("Bluetooth".into(), false)];
        let (to, heard) = begin(&s);
        to.send(Cmd::Silent(true)).unwrap();
        until(&heard, "silent", |l| l.air.is_some_and(|a| a.silent));
        drop((to, heard));
        // The bar was restarted meanwhile.
        for _ in 0..100 {
            if *s.rest.lock().unwrap() != Rest::default() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (to, heard) = begin(&s);
        until(&heard, "still silent", |l| l.air.is_some_and(|a| a.silent));
        to.send(Cmd::Silent(false)).unwrap();
        until(&heard, "back", |l| l.air.is_some_and(|a| !a.silent));
        assert_eq!(s.radios(), [("Wi-Fi".to_string(), true), ("Bluetooth".to_string(), false)]);
        // One of them does not let itself be switched.
        *s.stuck.lock().unwrap() = Some("Wi-Fi".into());
        to.send(Cmd::Silent(true)).unwrap();
        until(&heard, "refused", |l| l.air.is_some_and(|a| a.refused && !a.silent));
    }
    #[test]
    fn what_windows_answers() {
        assert_eq!(trouble(VpnManagementErrorStatus::Ok), Ok(()));
        assert_eq!(trouble(VpnManagementErrorStatus::UserNamePassword), Err(Trouble::Ask));
        assert_eq!(trouble(VpnManagementErrorStatus::NoConnection), Err(Trouble::Offline));
        assert_eq!(trouble(VpnManagementErrorStatus(99)), Err(Trouble::Other));
        assert_eq!((refusal(TetheringOperationStatus::AlreadyOn, true), refusal(TetheringOperationStatus::AlreadyOn, false)), (Ok(()), Err(Refusal::Other)));
        assert_eq!(refusal(TetheringOperationStatus::WiFiDeviceOff, true), Err(Refusal::WifiOff));
    }
}
