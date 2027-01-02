// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The one link a mail was sent for: "Sign in now", "Confirm your address". Runs on this PC only, and nothing here ever follows a link.
//!
//! A wrong button is worse than none. So the mail has to speak of it and the words of the link as well, the link has to carry something
//! nobody can guess, and it has to lead to the house that wrote or to one that carries mails for others. With two such links there is none.
//!
//! Such a link is as good as a password. It is in no `Debug`, and its memory is wiped when it goes.
use crate::letter::{host, pretends, Block};

/// What the link does, which is the word on its button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    SignIn,
    Confirm,
}
impl Deed {
    pub fn word(self) -> &'static str {
        match self {
            Deed::SignIn => "Sign in",
            Deed::Confirm => "Confirm",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Pass {
    to: String,
    pub deed: Deed,
}
impl Pass {
    /// Only for the click.
    pub fn to(&self) -> &str {
        &self.to
    }
    /// The house it leads to, as it is.
    pub fn house(&self) -> &str {
        host(&self.to)
    }
    /// The same in short. The end of a name is what says whose it is, so that is what stays.
    pub fn short(&self, most: usize) -> String {
        short(self.house(), most)
    }
}
impl std::fmt::Debug for Pass {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Pass({:?})", self.deed)
    }
}
impl Drop for Pass {
    fn drop(&mut self) {
        let mut b = std::mem::take(&mut self.to).into_bytes();
        b.fill(0);
        std::hint::black_box(&b);
    }
}

fn short(house: &str, most: usize) -> String {
    if house.len() <= most {
        return house.to_lowercase();
    }
    let house = house.to_lowercase();
    // Whole words of it if they fit.
    let from = house.char_indices().filter(|(_, c)| *c == '.').map(|(i, _)| i + 1).find(|i| house.len() - i < most);
    let from = from.filter(|i| house[*i..].contains('.')).unwrap_or(house.len() - most.saturating_sub(1).min(house.len()));
    format!("…{}", house.get(from..).unwrap_or(&house))
}

/// What is known about a mail.
pub struct Mail<'a> {
    pub subject: &'a str,
    /// Who wrote it, as they call themselves, and their address.
    pub name: &'a str,
    pub address: &'a str,
    pub blocks: &'a [Block],
    /// Every link in it, also the same one twice: how many blocks stand before it, its words, and where it leads.
    pub links: &'a [(usize, String, String)],
}

// Words below are written as people write them and compared without capitals and accents. Of each the beginning counts, or all of it if
// it has three letters or less, or a `=` behind it. Between two of them there may be two others, but none where `_` stands. Those of languages
// that set no spaces are looked for as they are.

#[rustfmt::skip]
const SIGN: &[&str] = &[
    "sign_in", "signing_in", "signin", "log_in", "logging_in", "login", "magic_link", "connexion", "connecter", "connectez", "lien_magique", "anmelden",
    "anmeldung", "anmeldelink", "einloggen", "magischer_link", "iniciar_sesion", "inicia_sesion", "inicie_sesion", "inicio_de_sesion", "acceder",
    "accede_a", "enlace_magico", "entrar", "accedi", "accedere", "accesso", "link_magico", "iniciar_sessao", "inicie_sessao", "acessar", "zaloguj",
    "logowani", "magiczny_link", "войти", "войдите", "вход", "входа", "přihlásit", "přihlášení", "přihlaste", "bejelentkez", "giriş", "oturum_aç",
    "đăng_nhập", "inloggen", "aanmelden", "ログイン", "サインイン", "로그인", "登录", "登入", "登錄",
];
#[rustfmt::skip]
const VERBS: &[&str] = &[
    "verif", "confirm", "activat", "validat", "vérifi", "activer", "activez", "activation", "valider", "validez", "bestätig", "verifizier", "aktivier",
    "activar", "activa", "active", "conferm", "attiv", "ativar", "ative", "potwierdz", "potwierdź", "zweryfik", "weryfik", "aktyw", "подтверд",
    "активир", "potvrd", "potvrz", "ověř", "aktiv", "megerősít", "erősítse", "aktivál", "igazol", "doğrula", "onayla", "etkinleştir", "xác_minh",
    "xác_nhận", "kích_hoạt", "bevestig", "verifieer", "activeer",
];
#[rustfmt::skip]
const THINGS: &[&str] = &[
    "email", "mail", "mailadres", "emailadres", "courriel", "address", "adresse", "account", "compte", "konto", "cuenta", "conta=", "correo",
    "registration", "inscription", "registrierung", "registro", "iscrizione", "rejestracj", "registrac", "dirección", "indirizzo", "endereço", "adres",
    "адрес", "почт", "аккаунт", "учетн", "účet", "účtu", "fiók", "cím", "posta", "hesab", "hesap", "kayıt", "tài_khoản",
];
/// The same where no spaces are set: both within one sentence.
const DENSE_VERBS: &[&str] = &["確認", "認証", "有効", "인증", "확인", "활성화", "验证", "驗證", "确认", "激活", "启用", "啟用"];
const DENSE_THINGS: &[&str] = &["メール", "アドレス", "アカウント", "이메일", "메일", "계정", "邮箱", "邮件", "郵件", "信箱", "账号", "账户", "帳號", "帳戶"];
const NOW: &[&str] = &["now", "maintenant", "jetzt", "ahora", "ora", "adesso", "agora", "teraz", "сейчас", "nyní", "most", "şimdi", "ngay", "nu"];
/// Around a link to sign in with: nobody has to have asked for it, it is good once, and not for long.
#[rustfmt::skip]
const ASKED: &[&str] = &[
    "ignor", "expir", "minut", "hour", "once", "one_time", "single_use", "magic", "request", "safely", "demand", "heure", "unique", "seule_fois",
    "magique", "abgelaufen", "gültig", "angefordert", "einmal", "stunde", "solicit", "caduca", "una_vez", "ignora", "richiest", "scade", "una_volta",
    "pedido", "pediu", "jednoraz", "wygas", "ważn", "zignoruj", "запрашив", "запрос", "игнорир", "минут", "действ", "platn", "neplat", "nežádal",
    "figyelmen", "perc=", "percig", "érvényes", "dakika", "görmezden", "talep", "bỏ_qua", "phút", "yêu_cầu", "negeer", "aangevraagd", "分", "無視",
    "リクエスト", "무시", "요청", "忽略",
];

/// A new password is what phishing imitates most.
#[rustfmt::skip]
const PASSWORD: &[&str] = &[
    "reset", "password", "passwort", "kennwort", "mot_de_passe", "contraseña", "senha", "palavra_passe", "haslo", "hasła", "hasło", "парол", "hesl",
    "jelszó", "jelszav", "şifre", "parola", "mật_khẩu", "wachtwoord", "forgot", "réinitialis", "zurücksetz", "パスワード", "비밀번호", "密码", "密碼",
];
/// Somebody has signed in, or something is wrong: there is nothing to confirm, or somebody wants to frighten.
#[rustfmt::skip]
const ALARM: &[&str] = &[
    "new_sign_in", "new_signin", "new_login", "new_log_in", "new_device", "nouvelle_connexion", "nouvel_appareil", "neue_anmeldung", "neuer_login",
    "neues_gerät", "neuen_gerät", "nuevo_inicio", "nuevo_acceso", "nuevo_dispositivo", "nuovo_accesso", "nuovo_dispositivo", "novo_login",
    "novo_acesso", "novo_dispositivo", "nowe_logowanie", "nowego_urządzenia", "nowe_urządzenie", "новый_вход", "новое_устройство", "nového_zařízení",
    "nové_přihlášení", "új_bejelentkez", "yeni_giriş", "yeni_cihaz", "nieuwe_inlog", "detected", "détecté", "erkannt", "unusual", "inhabituel",
    "ungewöhnlich", "inusual", "insolit", "suspicious", "suspect", "verdächtig", "sospech", "sospett", "suspeit", "podejrzan", "подозр", "suspend",
    "gesperrt", "sperrung", "blocked", "bloqué", "blockiert", "bloquead", "bloccat", "zablokow", "заблокир", "zablokov", "restrict", "restreint",
    "urgent", "overdue", "新しいログイン", "新しいデバイス", "새로운로그인", "새기기", "新设备", "新裝置", "異常", "异常",
];
/// It is about something else, and signing in or confirming is only on the way there.
#[rustfmt::skip]
const OTHER: &[&str] = &[
    "alert", "review", "activity", "activité", "aktivität", "successful", "réussie", "order", "commande", "bestell", "pedido", "ordine", "ordini",
    "zamówien", "заказ", "objednáv", "rendelés", "sipariş", "đơn_hàng", "注文", "주문", "订单", "訂單", "invoice", "bill=", "billing", "factur", "rechnung",
    "fattur", "faktur", "fatura", "számla", "счёт", "請求", "청구", "发票", "發票", "payment", "paiement", "payer", "zahlung", "pago", "pagament", "płatnoś",
    "оплат", "плат", "platb", "fizet", "ödeme", "支払", "결제", "付款", "purchase", "achat", "kauf", "compra", "acquist", "zakup", "parcel", "package",
    "colis", "paket", "paquete", "pacco", "paczk", "посылк", "balík", "csomag", "kargo", "配送", "配達", "包裹", "deliver", "livraison", "liefer", "entrega",
    "consegna", "spedizion", "dostaw", "доставк", "doručen", "teslimat", "shipping", "shipment", "versand", "expédition", "envío", "offer", "offre",
    "angebot", "oferta", "offert", "предложен", "nabídk", "ajánlat", "teklif", "discount", "remise", "rabat", "descuento", "sconto", "desconto",
    "скидк", "slev", "kedvezmény", "indirim", "promo", "coupon", "voucher", "gutschein", "gift", "cadeau", "geschenk", "regalo", "prezent", "подарок",
    "sale", "sales", "soldes", "deal", "deals", "trial", "essai", "newsletter", "infolettre", "рассылк", "subscri", "abonn", "abonnement", "suscrip",
    "assinatura", "subskrypc", "подписк", "odběr", "booking", "reserv", "réserv", "buchung", "prenota", "rezerwac", "брон", "rezervac", "foglalás",
    "rezervasyon", "予約", "예약", "预订", "appointment", "rendez_vous", "termin=", "termine=", "cita=", "appuntament", "consulta", "wizyt", "встреч",
    "időpont", "randevu", "event=", "events=", "événement", "veranstaltung", "evento", "webinar", "webinaire", "meeting", "réunion", "attendance",
    "présence", "participa", "invit", "einlad", "zaprosz", "приглаш", "pozván", "meghív", "davet", "招待", "초대", "邀请", "邀請", "join", "rejoind", "rejoign",
    "beitret", "unirte", "únete", "unisciti", "dołącz", "card", "carte", "karte", "tarjeta", "cartão", "kart", "bank", "banqu", "banca", "transfer",
    "virement", "überweis", "przelew", "перевод", "donat", "spende", "survey", "sondage", "enquête", "umfrage", "encuesta", "vote", "rsvp", "quote",
    "devis", "points", "reward", "récompens", "win", "won", "gagn", "gewinn", "ganar", "prize", "vip", "exclusi", "benefit", "avantage", "document",
    "signature", "share", "partag", "statement", "relevé", "kontoauszug", "report", "rapport", "bericht", "cart", "panier", "warenkorb", "carrito",
    "carrello", "koszyk", "корзин", "ticket", "billet", "job", "emploi", "notification", "news", "week", "view", "see", "discover", "découvr", "voir",
    "entdeck", "descubr", "scopri", "refund", "rembours", "erstatt", "reembols", "rimbors", "zwrot", "возврат", "tax", "impôt", "steuer", "deduct",
    "phone", "téléphone", "telefon",
];
/// Something waits in there. "Ignore this message" is another thing, so these only count in the subject and on the link.
const UNREAD: &[&str] = &["message", "nachricht", "mensaje", "messaggi", "mensagem", "wiadomoś", "сообщен", "zpráv", "üzenet", "mesaj", "tin_nhắn", "メッセージ", "메시지", "消息", "訊息"];
/// Who can leave the list got it with many others.
#[rustfmt::skip]
const MANY: &[&str] = &[
    "unsubscrib", "désabonn", "désinscri", "abmelden", "abbestell", "darse_de_baja", "darte_de_baja", "cancelar_suscripción", "disiscri",
    "annulla_iscrizione", "cancelar_inscrição", "descadastr", "wypisz", "zrezygnuj", "отписат", "odhlásit", "leiratkoz", "abonelikten", "hủy_đăng_ký",
    "uitschrijv", "afmelden", "view_in_browser", "view_in_your_browser", "view_online", "version_en_ligne", "voir_dans_le_navigateur",
    "im_browser_ansehen", "ver_en_el_navegador", "配信停止", "수신거부", "退订", "退訂", "取消訂閱",
];
const AGAIN: &[&str] = &["re", "fw", "fwd", "tr", "aw", "wg", "rv", "sv", "vs", "odp", "pd", "ynt", "回复", "回覆", "转发", "轉寄"];

/// These carry the mails and the links of others, or open their doors for them. Such a link is honest, and its name is shown as it is.
#[rustfmt::skip]
const CARRIERS: &[&str] = &[
    "sendgrid.net", "mailgun.org", "mailgun.net", "customeriomail.com", "customer.io", "mandrillapp.com", "pstmrk.it", "awstrack.me",
    "sparkpostmail.com", "mjt.lu", "mailjet.com", "sendibt2.com", "sendibt3.com", "sendibm1.com", "brevo.com", "hubspotlinks.com", "intercom.io",
    "resend-clicks.com", "supabase.co", "auth0.com", "clerk.accounts.dev", "stytch.com",
];
/// Everybody can have a place below these, so the name before it is the one that counts.
#[rustfmt::skip]
const SHARED: &[&str] = &[
    "vercel.app", "netlify.app", "github.io", "gitlab.io", "pages.dev", "workers.dev", "web.app", "firebaseapp.com", "herokuapp.com", "onrender.com",
    "fly.dev", "azurewebsites.net", "cloudfront.net", "amazonaws.com", "blogspot.com", "wordpress.com", "myshopify.com", "zendesk.com", "weebly.com",
    "wixsite.com",
];
const SECOND: &[&str] = &["co", "com", "org", "net", "gov", "ac", "edu", "gouv", "or", "ne", "go", "gob", "nom"];

/// More than this is no mail for one click.
const WORDS: usize = 300;
const LINKS: usize = 12;

fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' | 'ă' | 'ạ' => 'a',
        'è' | 'é' | 'ê' | 'ë' | 'ę' | 'ě' => 'e',
        'ё' => 'е',
        'ì' | 'í' | 'î' | 'ï' | 'ı' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ő' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ű' | 'ů' => 'u',
        'ý' | 'ÿ' => 'y',
        'ç' | 'ć' | 'č' => 'c',
        'ñ' | 'ń' | 'ň' => 'n',
        'ł' => 'l',
        'ř' => 'r',
        'ś' | 'š' | 'ş' | 'ș' => 's',
        'ť' => 't',
        'ď' => 'd',
        'ğ' => 'g',
        'ż' | 'ź' | 'ž' => 'z',
        c => c,
    }
}
fn dense(s: &str) -> bool {
    s.chars().any(|c| c >= '\u{2e80}')
}

/// Words, and where a sentence begins.
struct Text {
    words: Vec<(String, bool)>,
    /// All of it without spaces, for those languages that set none. Empty if it is in none of them.
    solid: String,
}
impl Text {
    fn new(s: &str) -> Text {
        let mut words: Vec<(String, bool)> = vec![];
        let (mut word, mut cut) = (String::new(), true);
        for c in s.chars().chain([' ']) {
            match c {
                '\u{300}'..='\u{36f}' | '\u{ad}' => {}
                c if c.is_alphanumeric() => word.push(fold(c)),
                c => {
                    if !word.is_empty() {
                        match words.last_mut() {
                            // "e-mail" and "E Mail" are one word.
                            Some(last) if last.0 == "e" && word.starts_with("mail") && !cut => last.0.push_str(&word),
                            _ => words.push((std::mem::take(&mut word), cut)),
                        }
                        word.clear();
                        cut = false;
                    }
                    cut |= matches!(c, '.' | '!' | '?' | '\n' | ';' | '…');
                }
            }
        }
        let solid =
            if dense(s) { s.chars().filter(|c| !c.is_whitespace()).map(|c| if matches!(c, '。' | '！' | '？' | '!' | '?' | '.') { '\n' } else { fold(c) }).collect() } else { String::new() };
        Text { words, solid }
    }
    fn is(&self, at: usize, piece: &str) -> bool {
        let Some((w, _)) = self.words.get(at) else { return false };
        let (piece, whole) = piece.strip_suffix('=').map_or((piece, piece.chars().count() < 4), |p| (p, true));
        let mut of = piece.chars().map(fold);
        let mut all = w.chars();
        let begins = of.all(|c| all.next() == Some(c));
        begins && (!whole || all.next().is_none())
    }
    /// Where `pattern`, whose words follow each other at once, ends if it begins here.
    fn run(&self, at: usize, pattern: &str) -> Option<usize> {
        let mut i = at;
        for piece in pattern.split('_') {
            if !self.is(i, piece) || i > at && self.words[i].1 {
                return None;
            }
            i += 1;
        }
        Some(i)
    }
    fn places(&self, list: &[&str]) -> Vec<(usize, usize)> {
        (0..self.words.len()).filter_map(|at| list.iter().filter(|p| !dense(p)).find_map(|p| self.run(at, p)).map(|end| (at, end))).collect()
    }
    fn has(&self, list: &[&str]) -> bool {
        !self.solid.is_empty() && list.iter().any(|p| dense(p) && self.solid.contains(p)) || (0..self.words.len()).any(|at| list.iter().any(|p| !dense(p) && self.run(at, p).is_some()))
    }
    /// "Confirm your address", "E-Mail-Adresse bestätigen".
    fn confirms(&self) -> bool {
        let (verbs, things) = (self.places(VERBS), self.places(THINGS));
        let near = |a: (usize, usize), b: (usize, usize)| b.0 >= a.1 && b.0 - a.1 <= 3 && !self.words[a.1..=b.0].iter().any(|w| w.1);
        verbs.iter().any(|v| things.iter().any(|t| near(*v, *t) || near(*t, *v)))
            || self.solid.split('\n').any(|s| DENSE_VERBS.iter().any(|v| s.contains(v)) && DENSE_THINGS.iter().any(|t| s.contains(t)))
    }
    /// Nothing but "Confirm" or "Verify now".
    fn only_confirms(&self) -> bool {
        match self.words.len() {
            1 if dense(&self.solid) => self.solid.chars().count() <= 8 && DENSE_VERBS.iter().any(|v| self.solid.contains(v)),
            1..=3 => self.places(VERBS).first().is_some_and(|v| v.0 == 0 && (v.1..self.words.len()).all(|i| NOW.iter().any(|n| self.is(i, n)))),
            _ => false,
        }
    }
    fn signs(&self) -> bool {
        self.has(SIGN)
    }
    /// "-20 %", "12 €".
    fn money(s: &str) -> bool {
        let c: Vec<char> = s.chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}')).collect();
        c.windows(2).any(|w| w[0].is_ascii_digit() && matches!(w[1], '%' | '€' | '£' | '$' | '¥' | '₽' | '₩') || matches!(w[0], '€' | '£' | '$' | '¥' | '₩') && w[1].is_ascii_digit())
    }
    /// The words of this text without the name of whoever wrote it: "Ticketmaster" sells tickets, and signing in there is no less that.
    fn without(mut self, names: &[String]) -> Text {
        self.words.retain(|w| !names.contains(&w.0));
        self
    }
}

/// The name a house has bought, without what stands before and behind it.
fn brand(house: &str) -> &str {
    let house = house.trim_end_matches('.');
    let own = SHARED.iter().find_map(|s| house.strip_suffix(s)?.strip_suffix('.'));
    if let Some(own) = own {
        return own.rsplit('.').next().unwrap_or(own);
    }
    let parts: Vec<&str> = house.split('.').collect();
    let n = parts.len();
    let second = n > 2 && parts[n - 1].len() == 2 && SECOND.contains(&parts[n - 2]);
    parts.get(n.wrapping_sub(if second { 3 } else { 2 })).copied().unwrap_or("")
}
/// A name of a house that is one, in letters that cannot be taken for others.
fn sound(house: &str) -> bool {
    let parts: Vec<&str> = house.split('.').collect();
    parts.len() > 1
        && house.len() <= 120
        && parts.iter().all(|p| !p.is_empty() && !p.starts_with("xn--") && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        && parts.last().is_some_and(|p| p.len() > 1 && p.bytes().all(|b| b.is_ascii_alphabetic()))
}
/// Only `https`: what is as good as a password does not travel where everybody on the way can read it. No name or password before the
/// house and no door of its own, which services do not need and liars do.
fn safe(to: &str) -> bool {
    let low = to.to_ascii_lowercase();
    let Some(rest) = low.strip_prefix("https://") else { return false };
    let all = rest.split(['/', '?', '#']).next().unwrap_or("");
    let bare = all.strip_suffix(":443").unwrap_or(all);
    !to.contains('\\') && sound(bare) && to.is_ascii()
}
/// The longest thing in it nobody can guess. A link without one is the same for everybody, so it signs nobody in.
fn secret(to: &str) -> Option<&str> {
    let rest = to.split_once("://")?.1;
    let rest = &rest[rest.find(['/', '?', '#'])?..];
    let mut best: Option<&str> = None;
    for piece in rest.split(['/', '?', '#', '&', ';']) {
        let (name, value) = piece.split_once('=').unwrap_or(("", piece));
        let low = name.to_ascii_lowercase();
        if low.starts_with("utm_") {
            continue;
        }
        let named = ["token", "code", "key", "otp", "hash", "ticket", "secret", "signature", "nonce"].iter().any(|n| low.contains(n)) && value.len() >= 6;
        let hex = value.len() >= 32 && value.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
        let odd = |s: &str| {
            let of = |f: fn(&u8) -> bool| s.bytes().filter(f).count();
            let (digits, small, large) = (of(u8::is_ascii_digit), of(u8::is_ascii_lowercase), of(u8::is_ascii_uppercase));
            s.len() >= 16 && (digits > 0 && small + large > 0 || small > 2 && large > 2)
        };
        if (named || hex || value.split(|c: char| !c.is_ascii_alphanumeric()).any(odd)) && best.is_none_or(|b| b.len() < value.len()) {
            best = Some(value);
        }
    }
    best
}
fn carried(house: &str) -> bool {
    CARRIERS.iter().any(|c| house == *c || house.strip_suffix(c).is_some_and(|h| h.ends_with('.')))
}
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).map(fold).collect()
}
/// It belongs to whoever wrote, by their address. The name they go by says nothing: anybody can call themselves a bank.
fn theirs(house: &str, m: &Mail) -> bool {
    let at = m.address.rsplit_once('@').map_or(String::new(), |a| a.1.to_lowercase());
    // Where everybody can have a place for nothing, "bank.vercel.app" belongs to no bank. Only who writes from there as well is the same.
    if SHARED.iter().any(|s| house.strip_suffix(s).is_some_and(|h| h.is_empty() || h.ends_with('.'))) {
        return house == at;
    }
    let (of, from) = (plain(brand(house)), plain(brand(&at)));
    !of.is_empty() && (of == from || of.len() > 3 && from.contains(&of))
}
/// The house of a carrier says nothing about who wrote. So at least the name beside it has to be that of the address.
fn goes_by_it(m: &Mail) -> bool {
    let at = m.address.rsplit_once('@').map_or(String::new(), |a| a.1.to_lowercase());
    let (of, name) = (plain(brand(&at)), plain(m.name));
    of.len() > 1 && name.contains(&of) || m.name == m.address
}
/// The words of a link name a house somewhere, and it is another one.
fn lies(words: &str, to: &str) -> bool {
    pretends(words, to) || words.split_whitespace().any(|w| pretends(w.trim_matches(|c: char| !c.is_alphanumeric()), to))
}
fn bare(words: &str) -> bool {
    words.starts_with("https://") || words.starts_with("http://")
}

/// What is said right before a link that has no words of its own.
fn before(m: &Mail, i: usize) -> String {
    let (at, words, _) = &m.links[i];
    let text = |b: &Block| match b {
        Block::Title(s) | Block::Text(s) | Block::Item(s) => Some(s.clone()),
        _ => None,
    };
    let Some(last) = at.checked_sub(1).and_then(|n| m.blocks.get(n)).and_then(text) else {
        return String::new();
    };
    let (mut s, within) = last.find(words.as_str()).map_or((last.as_str(), false), |n| (&last[..n], true));
    // What belongs to the link before it is not said about this one.
    if let Some(n) = m.links[..i].iter().filter(|l| l.0 == *at).filter_map(|l| s.find(l.1.as_str()).map(|n| n + l.1.len())).max() {
        s = &s[n..];
    }
    let s = if within && plain(s).is_empty() { at.checked_sub(2).and_then(|n| m.blocks.get(n)).and_then(text).unwrap_or_default() } else { s.to_string() };
    let from = s.char_indices().rev().nth(200).map_or(0, |x| x.0);
    s[from..].to_string()
}

/// Both are the same way in, written twice.
fn same(a: &str, b: &str) -> bool {
    let way = |s: &str| s.split(['?', '#']).next().unwrap_or("").trim_end_matches('/').to_string();
    a == b || way(a) == way(b) && secret(a) == secret(b)
}

pub fn find(m: &Mail) -> Option<Pass> {
    let first = m.subject.split([':', '：']).next().unwrap_or("").trim();
    if first.len() < m.subject.trim().len() && AGAIN.iter().any(|a| plain(first) == *a) {
        return None;
    }
    let names = [plain(m.name), m.address.rsplit_once('@').map_or(String::new(), |a| plain(brand(&a.1.to_lowercase())))];
    // Before anything is read closely: is there a link that could be it?
    if !m.links.iter().any(|l| safe(&l.2) && secret(&l.2).is_some()) {
        return None;
    }
    let mut body = String::new();
    for b in m.blocks {
        if let Block::Title(s) | Block::Text(s) | Block::Item(s) = b {
            body.push_str(s);
            body.push('\n');
        }
    }
    let about = Text::new(m.subject);
    let says = Text::new(&body);
    let mut all: Vec<&str> = m.links.iter().map(|l| l.2.as_str()).collect();
    all.sort_unstable();
    all.dedup();
    if says.words.len() > WORDS || body.len() > 12_000 || all.len() > LINKS {
        return None;
    }
    let labels: Vec<Text> = m.links.iter().map(|l| if bare(&l.1) { Text::new("") } else { Text::new(&l.1) }).collect();
    if says.has(MANY) || labels.iter().any(|l| l.has(MANY)) || says.has(ALARM) || Text::money(m.subject) || Text::money(&body) {
        return None;
    }
    let head = Text::new(m.subject).without(&names);
    if [PASSWORD, ALARM, OTHER, UNREAD].iter().any(|l| head.has(l)) {
        return None;
    }
    // A mail about a new password says so where it asks for it.
    if labels.iter().any(|l| l.has(PASSWORD)) {
        return None;
    }
    // If the subject is about it, that is what the mail is about. Otherwise nothing else may be in it.
    let clear = about.signs() || about.confirms();
    if !clear && [PASSWORD, OTHER].iter().any(|l| says.has(l)) {
        return None;
    }
    let (signs, confirms) = (about.signs() || says.signs(), about.confirms() || says.confirms());
    let asked = says.has(ASKED) || about.has(ASKED);

    let mut found: Option<Pass> = None;
    for (i, (_, words, to)) in m.links.iter().enumerate() {
        let house = host(to).to_lowercase();
        if lies(words, to) {
            // Who carries mails writes the links anew and leaves their words. From anybody else that is a trap, and then nothing in this mail is to be trusted.
            if carried(&house) && bare(words) {
                continue;
            }
            return None;
        }
        let naked = bare(words);
        let said = if naked { before(m, i) } else { words.clone() };
        let label = Text::new(&said);
        if !naked && label.words.len() > 8 {
            continue;
        }
        // "Confirm: https://…"
        let confirm = label.confirms() || Text::new(said.trim_end().lines().last().unwrap_or("")).only_confirms();
        let sign = label.signs();
        if !confirm && !sign {
            continue;
        }
        let label = label.without(&names);
        if [PASSWORD, ALARM, OTHER, UNREAD].iter().any(|l| label.has(l)) {
            continue;
        }
        // "Sign in" in the corner of a page leads to where everybody signs in.
        if secret(to).is_none() {
            continue;
        }
        if !(confirm && confirms || (signs || confirms) && asked) {
            continue;
        }
        if !safe(to) || !theirs(&house, m) && !(carried(&house) && goes_by_it(m)) {
            return None;
        }
        match &found {
            Some(p) if same(&p.to, to) => {}
            Some(_) => return None,
            None => found = Some(Pass { to: to.clone(), deed: if confirm { Deed::Confirm } else { Deed::SignIn } }),
        }
    }
    found
}

#[cfg(test)]
mod tests;
