// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Mails as services send them, all made up.
use super::*;
use crate::letter::Letter;

const T: &str = "eyJhbGciOiJIUzI1NiJ9.x7Kq2mVb93LpQz";

/// A page the way most tools for mails build it: frames that take the size away from their letters, and give it back to the words.
fn page(from: &str, subject: &str, words: &[&str], links: &[(&str, &str)]) -> Vec<u8> {
    let row = |inner: String| format!("<tr><td align=\"left\" style=\"font-size:0px;padding:10px 25px;word-break:break-word\">{inner}</td></tr>");
    let mut rows: String = words.iter().map(|w| row(format!("<div style=\"font-family:Inter,Arial;font-size:16px;line-height:24px\">{w}</div>"))).collect();
    for (w, to) in links {
        let to = to.replace('&', "&amp;");
        rows +=
            &row(format!("<table role=\"presentation\"><tbody><tr><td bgcolor=\"#222\"><a href=\"{to}\" style=\"font-size:15px;color:#fff\" target=\"_blank\"> {w} </a></td></tr></tbody></table>"));
    }
    format!(
        "From: {from}\r\nSubject: {subject}\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<!doctype html><html><head><title></title><style>p{{margin:0}}</style></head><body><div style=\"display:none\">Hi</div>\
         <div style=\"font-size:0px\"><!--[if mso]><table><tr><td><![endif]--><table role=\"presentation\"><tbody>{rows}</tbody></table></div></body></html>\r\n"
    )
    .into_bytes()
}
fn plain(from: &str, subject: &str, body: &str) -> Vec<u8> {
    format!("From: {from}\r\nSubject: {subject}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n", body.replace('\n', "\r\n")).into_bytes()
}
fn read(m: &[u8]) -> Option<Pass> {
    Letter::read(m).pass
}

use Deed::*;

/// Who wrote, the subject, the words, the words of the link, and what the button does.
type Row = (&'static str, &'static str, &'static [&'static str], &'static str, Deed);
const YES: &[Row] = &[
    (
        "Better Stack <hello@stack.example>",
        "Sign in to Better Stack",
        &["Hey! Welcome back!", "If you didn't request this e-mail, you can safely ignore it.", "We will sign you in magically."],
        "Sign in now",
        SignIn,
    ),
    ("Acme <no-reply@acme.example>", "Your magic link", &["Click below to log in. This link expires in 10 minutes and can only be used once."], "Log in to Acme", SignIn),
    ("Acme <no-reply@acme.example>", "Log in to Acme", &["Use this button to log in. If you did not request it, ignore this email."], "Log in", SignIn),
    ("Acme <no-reply@acme.example>", "Verify your email address", &["Thanks for signing up! Please verify your email address."], "Verify email", Confirm),
    ("Acme <no-reply@acme.example>", "Please confirm your account", &["One more step and you are in."], "Confirm", Confirm),
    ("Acme <no-reply@acme.example>", "Welcome to Acme", &["Hi Anne,", "Please confirm your email address to get started."], "Confirm my email address", Confirm),
    ("Acme <no-reply@acme.example>", "Activate your Acme account", &["Your account is nearly ready."], "Activate my account", Confirm),
    ("Acme <no-reply@acme.example>", "Finish signing in", &["Somebody asked to sign in to your account. The link is good for 15 minutes."], "Verify sign-in", SignIn),
    ("Acme <no-reply@acme.example>", "Your link for Acme", &["Click the button to log in. This link expires in one hour."], "Login", SignIn),
    ("Acme <ne-pas-repondre@acme.example>", "Votre lien de connexion", &["Bonjour Anne,", "Ce lien est valable 10 minutes. Vous n’avez rien demandé ? Ignorez ce message."], "Se connecter", SignIn),
    ("Acme <ne-pas-repondre@acme.example>", "Connexion à Acme", &["Cliquez sur le bouton pour vous connecter. Le lien expire dans une heure."], "Me connecter à Acme", SignIn),
    ("Acme <ne-pas-repondre@acme.example>", "Confirmez votre adresse e-mail", &["Plus qu’une étape pour créer votre compte."], "Confirmer mon adresse", Confirm),
    ("Acme <ne-pas-repondre@acme.example>", "Bienvenue chez Acme", &["Pour terminer, activez votre compte."], "Activer mon compte", Confirm),
    ("Acme <ne-pas-repondre@acme.example>", "Vérification de votre e-mail", &["Nous devons vérifier que cette adresse est bien la vôtre."], "Vérifier", Confirm),
    ("Acme <noreply@acme.example>", "Bestätigen Sie Ihre E-Mail-Adresse", &["Nur noch ein Schritt."], "E-Mail-Adresse bestätigen", Confirm),
    ("Acme <noreply@acme.example>", "Ihr Anmeldelink", &["Der Link ist 15 Minuten gültig. Nicht angefordert? Dann ignorieren Sie diese E-Mail."], "Jetzt anmelden", SignIn),
    ("Acme <noreply@acme.example>", "Confirma tu correo electrónico", &["Ya casi está."], "Confirmar mi correo", Confirm),
    ("Acme <noreply@acme.example>", "Inicia sesión en Acme", &["Este enlace caduca en 10 minutos. Si no lo has solicitado, ignora este mensaje."], "Iniciar sesión", SignIn),
    ("Acme <noreply@acme.example>", "Conferma il tuo indirizzo email", &["Manca solo un passo."], "Conferma email", Confirm),
    ("Acme <noreply@acme.example>", "Accedi ad Acme", &["Il link scade tra 10 minuti. Se non l’hai richiesto, ignora questa email."], "Accedi", SignIn),
    ("Acme <noreply@acme.example>", "Confirme seu e-mail", &["Falta pouco."], "Confirmar e-mail", Confirm),
    ("Acme <noreply@acme.example>", "Potwierdź swój adres e-mail", &["Został jeszcze jeden krok."], "Potwierdź adres", Confirm),
    ("Acme <noreply@acme.example>", "Zaloguj się do Acme", &["Link wygasa za 10 minut. To nie Ty? Zignoruj tę wiadomość."], "Zaloguj się", SignIn),
    ("Acme <noreply@acme.example>", "Подтвердите адрес электронной почты", &["Остался один шаг."], "Подтвердить адрес", Confirm),
    ("Acme <noreply@acme.example>", "Вход в Acme", &["Ссылка действительна 10 минут. Если вы не запрашивали её, проигнорируйте письмо."], "Войти", SignIn),
    ("Acme <noreply@acme.example>", "Potvrďte svou e-mailovou adresu", &["Zbývá poslední krok."], "Potvrdit e-mail", Confirm),
    ("Acme <noreply@acme.example>", "Erősítse meg e-mail-címét", &["Már csak egy lépés."], "E-mail-cím megerősítése", Confirm),
    ("Acme <noreply@acme.example>", "E-posta adresinizi doğrulayın", &["Son bir adım kaldı."], "E-posta adresimi doğrula", Confirm),
    ("Acme <noreply@acme.example>", "Xác minh email của bạn", &["Chỉ còn một bước."], "Xác minh email", Confirm),
    ("Acme <noreply@acme.example>", "メールアドレスの確認", &["下のボタンを押して登録を完了してください。"], "メールアドレスを確認する", Confirm),
    ("Acme <noreply@acme.example>", "Acmeへのログイン", &["このリンクは10分間有効です。心当たりがない場合は無視してください。"], "ログイン", SignIn),
    ("Acme <noreply@acme.example>", "이메일 주소를 인증해 주세요", &["한 단계만 남았습니다."], "이메일 인증하기", Confirm),
    ("Acme <noreply@acme.example>", "请验证您的邮箱", &["只差一步。"], "验证邮箱", Confirm),
    ("Acme <noreply@acme.example>", "請驗證您的電子郵件", &["只差一步。"], "驗證", Confirm),
    ("Ticketmaster <hello@ticketmaster.example>", "Log in to Ticketmaster", &["This link expires in 10 minutes."], "Log in to Ticketmaster", SignIn),
];

const NO: &[(&str, &str, &[&str], &str)] = &[
    // News, shops and what they want to sell.
    ("Acme <news@acme.example>", "Our summer news", &["Here is what we built this month."], "Sign in"),
    ("Acme <news@acme.example>", "Log in and save 20% today", &["Your offer expires in 30 minutes."], "Log in"),
    ("Acme <news@acme.example>", "Activate your offer", &["Only until Sunday."], "Activate your offer"),
    ("Acme <news@acme.example>", "Verify your email address", &["Please verify your email address.", "Unsubscribe from these mails at any time."], "Verify email"),
    ("Acme <news@acme.example>", "Sign in to Acme", &["View in browser", "This link expires soon."], "Sign in"),
    ("Acme <news@acme.example>", "Confirm your subscription", &["You asked for our newsletter."], "Confirm my email"),
    ("Acme <news@acme.example>", "Activez votre remise", &["Votre compte vous attend."], "Activer mon compte"),
    ("Acme <news@acme.example>", "Connectez-vous pour découvrir nos soldes", &["L’offre expire dans 10 minutes."], "Se connecter"),
    ("Acme <news@acme.example>", "Aktivieren Sie Ihren Gutschein", &["Nur heute."], "Konto aktivieren"),
    ("Acme <news@acme.example>", "We miss you", &["Come back and see what is new."], "Log in"),
    ("Acme <news@acme.example>", "Your week at Acme", &["You had 12 visitors."], "Sign in now"),
    ("Acme <news@acme.example>", "Start your free trial", &["Confirm your account to begin."], "Confirm account"),
    // Orders, parcels, bills.
    ("Acme <shop@acme.example>", "Your order has shipped", &["Log in to follow it. The link expires in one hour."], "Log in"),
    ("Acme <shop@acme.example>", "Confirm your order", &["One click and we start."], "Confirm"),
    ("Acme <shop@acme.example>", "Confirm your delivery address", &["We could not find your house."], "Confirm your address"),
    ("Acme <shop@acme.example>", "Votre colis arrive demain", &["Confirmez votre adresse e-mail."], "Confirmer mon adresse"),
    ("Acme <shop@acme.example>", "Votre facture de décembre", &["Connectez-vous pour la lire."], "Se connecter"),
    ("Acme <shop@acme.example>", "Your invoice is ready", &["Sign in to view it."], "Sign in"),
    ("Acme <shop@acme.example>", "Ihre Bestellung 771204", &["Bestätigen Sie Ihre E-Mail-Adresse."], "E-Mail bestätigen"),
    ("Acme <shop@acme.example>", "Confirm your payment", &["Please confirm your account."], "Confirm payment"),
    ("Acme <shop@acme.example>", "Confirma tu pedido", &["Confirma tu correo."], "Confirmar correo"),
    ("Acme <shop@acme.example>", "Your account", &["Please confirm your email address.", "Total: 49 €"], "Confirm email"),
    ("Acme <shop@acme.example>", "Оплата заказа", &["Подтвердите адрес почты."], "Подтвердить адрес"),
    ("Acme <shop@acme.example>", "ご注文の確認", &["メールアドレスを確認してください。"], "メールアドレスを確認する"),
    // Appointments, invitations, people.
    ("Dr. Blum <praxis@acme.example>", "Bitte bestätigen Sie Ihren Termin", &["Morgen um 9 Uhr."], "Bestätigen"),
    ("Acme <hello@acme.example>", "Confirmez votre rendez-vous", &["Demain à 9 h."], "Confirmer"),
    ("Acme <hello@acme.example>", "Anne invited you to Atelier", &["Log in to join. The invitation expires in 7 days."], "Log in to join"),
    ("Acme <hello@acme.example>", "You have a new message", &["Log in to read it."], "Log in"),
    ("Acme <hello@acme.example>", "Confirm your attendance", &["Dinner on Thursday."], "Confirm"),
    ("Anne <anne@acme.example>", "Re: Verify your email address", &["Did it work?", "Please verify your email address."], "Verify email"),
    ("Anne <anne@acme.example>", "Fwd: Sign in to Acme", &["The link expires in 10 minutes."], "Sign in"),
    // Somebody has signed in, or wants to frighten.
    ("Acme <security@acme.example>", "New sign-in to your account", &["If this was not you, review your activity. You can ignore this email otherwise."], "Review activity"),
    ("Acme <security@acme.example>", "New login detected", &["Was it you? Ignore this email then."], "Sign in"),
    ("Acme <security@acme.example>", "Nouvelle connexion à votre compte", &["Si c’était vous, ignorez ce message."], "Se connecter"),
    ("Acme <security@acme.example>", "Neue Anmeldung erkannt", &["Waren Sie das? Dann ignorieren Sie diese Mail."], "Anmelden"),
    ("Acme <security@acme.example>", "Verify your account", &["Your account has been suspended."], "Verify account"),
    ("Acme <security@acme.example>", "Vérifiez votre compte", &["Une activité inhabituelle a été constatée."], "Vérifier mon compte"),
    // Passwords.
    ("Acme <security@acme.example>", "Reset your password", &["The link expires in 10 minutes. Ignore this email if you did not ask."], "Reset password"),
    ("Acme <security@acme.example>", "Reset your password", &["The link expires in 10 minutes."], "Sign in"),
    ("Acme <security@acme.example>", "Réinitialisation de votre mot de passe", &["Ce lien expire dans 10 minutes."], "Confirmer mon adresse"),
    ("Acme <security@acme.example>", "Your link for Acme", &["Use it to reset your password and log in. It expires in 10 minutes."], "Log in"),
    ("Acme <security@acme.example>", "Passwort zurücksetzen", &["Der Link ist 10 Minuten gültig."], "Anmelden"),
    ("Acme <security@acme.example>", "パスワードの再設定", &["このリンクは10分間有効です。"], "ログイン"),
    // The words of the link, or those of the mail, do not say it.
    ("Acme <hello@acme.example>", "Verify your email address", &["Please verify your email address."], "Get started"),
    ("Acme <hello@acme.example>", "Hello", &["How are you?"], "Confirm"),
    ("Acme <hello@acme.example>", "Sign in to Acme", &["You can find all your pictures there."], "Sign in"),
    ("Acme <hello@acme.example>", "Your report is ready", &["Sign in with your link, it expires in 2 hours."], "Sign in"),
    ("Acme <hello@acme.example>", "Confirm your bank account", &["One more step."], "Confirm account"),
];

fn link(from: &str) -> String {
    let house = from.rsplit_once('@').unwrap().1.trim_end_matches('>');
    format!("https://app.{house}/auth/callback?token={T}&from=mail")
}

#[test]
fn mails_for_one_click() {
    assert!(YES.len() >= 25);
    for (from, subject, words, label, deed) in YES {
        let to = link(from);
        let p = read(&page(from, subject, words, &[(label, &to)]));
        assert_eq!(p.as_ref().map(|p| (p.deed, p.to())), Some((*deed, to.as_str())), "{subject} / {label}");
        // The same without any markup.
        let text = format!("{}\n\n{label}: {to}\n\nAcme", words.join("\n\n"));
        let p = read(&plain(from, subject, &text));
        assert_eq!(p.as_ref().map(|p| p.to()), Some(to.as_str()), "plain: {subject} / {label}");
        // And with the small print most of them have.
        let help = "https://acme.example/help";
        let p = read(&page(from, subject, words, &[("", "https://acme.example"), (label, &to), ("Help", help), ("Privacy", "https://acme.example/privacy")]));
        assert_eq!(p.as_ref().map(|p| p.to()), Some(to.as_str()), "with others: {subject} / {label}");
    }
}
#[test]
fn mails_for_something_else() {
    assert!(NO.len() >= 40);
    for (from, subject, words, label) in NO {
        let to = link(from);
        assert_eq!(read(&page(from, subject, words, &[(label, &to)])), None, "{subject} / {label}");
        let text = format!("{}\n\n{label}: {to}\n\nAcme", words.join("\n\n"));
        assert_eq!(read(&plain(from, subject, &text)), None, "plain: {subject} / {label}");
    }
}

const FROM: &str = "Acme <no-reply@acme.example>";
fn verify(from: &str, to: &str) -> Option<Pass> {
    read(&page(from, "Verify your email address", &["Please verify your email address."], &[("Verify email", to)]))
}
#[test]
fn where_it_may_lead() {
    let ok = |from: &str, to: &str| assert!(verify(from, to).is_some(), "{from} {to}");
    let no = |from: &str, to: &str| assert_eq!(verify(from, to), None, "{from} {to}");
    ok(FROM, &format!("https://acme.example/v/{T}"));
    ok(FROM, "https://acme.example:443/verify/3f2a9c1e-77b0-4c1d-9a52-0b6f1f0c9d11");
    ok(FROM, "https://acme.example/confirm?code=482913");
    // Another end of the same name, and a name that goes before it.
    ok(FROM, &format!("https://login.acme.co.uk/v?t={T}"));
    ok("Acme <hi@mail-acme.example>", &format!("https://acme.example/v?t={T}"));
    ok("Acme <noreply@acme-1a2b.firebaseapp.com>", &format!("https://acme-1a2b.firebaseapp.com/__/auth/action?oobCode={T}"));
    // Anybody can call themselves that, and have such a place for nothing.
    no("Acme <x@post.example>", &format!("https://app.acme.example/v?t={T}"));
    no("Acme <x@post.example>", &format!("https://acme.vercel.app/v?t={T}"));
    no(FROM, &format!("https://acme.vercel.app/v?t={T}"));
    no("Acme <x@evil.vercel.app>", &format!("https://acme.vercel.app/v?t={T}"));
    // Those who carry mails for others.
    ok(FROM, &format!("https://u123.ct.sendgrid.net/ls/click?upn={T}"));
    ok(FROM, &format!("https://abcdefgh.supabase.co/auth/v1/verify?token={T}"));
    ok("The Acme Team <x@mail.acme.example>", &format!("https://u123.ct.sendgrid.net/ls/click?upn={T}"));
    ok("x@acme.example", &format!("https://u123.ct.sendgrid.net/ls/click?upn={T}"));
    // Behind a carrier nobody sees who it is, so the name must not be that of another.
    no("Bank <x@evil.test>", &format!("https://u123.ct.sendgrid.net/ls/click?upn={T}"));
    no("Bank <x@bank-login.test>", &format!("https://u123.ct.sendgrid.net/ls/click?upn={T}"));
    no("acme.example <x@evil.test>", &format!("https://u123.ct.sendgrid.net/ls/click?upn={T}"));
    // Somebody else.
    no(FROM, &format!("https://evil.example.net/v?t={T}"));
    no(FROM, &format!("https://acme.example.evil.test/v?t={T}"));
    no(FROM, &format!("https://notsendgrid.net/v?t={T}"));
    no(FROM, &format!("https://evil.vercel.app/v?t={T}"));
    // Readable on the way, a name before the house, a door of its own, a number, letters that look like others.
    no(FROM, &format!("http://acme.example/v?t={T}"));
    no(FROM, &format!("https://acme.example@evil.test/v?t={T}"));
    no(FROM, &format!("https://evil.test\\@acme.example/v?t={T}"));
    no(FROM, &format!("https://acme.example:8443/v?t={T}"));
    for house in ["192.168.1.10", "[::1]", "3232235786", "0x7f.1", "xn--acm-dma.example", "аcme.example", "acme.xn--p1ai", "localhost", "acme.example.", "acme..example", "%61cme.example"] {
        no("Acme <x@acme.example>", &format!("https://{house}/v?t={T}"));
    }
    // Nothing in it is a secret: everybody gets the same.
    for path in ["", "/login", "/login?utm_source=mail&utm_campaign=AbCdEf1234567890XyZ", "/verify-your-email-address-in-2026-now", "/verify?lang=en"] {
        no(FROM, &format!("https://acme.example{path}"));
    }
}
#[test]
fn words_that_name_another_house() {
    let one = |label: &str, to: &str| read(&page(FROM, "Sign in to Acme", &["The link expires in 10 minutes."], &[(label, to)]));
    let to = format!("https://acme.example/in?token={T}");
    assert!(one("Sign in to acme.example", &to).is_some());
    assert_eq!(one("Sign in to bank.example", &to), None);
    assert_eq!(one("https://bank.example/sign-in", &to), None);
    // One trap is enough for the whole mail.
    let two = [("Sign in", to.as_str()), ("www.bank.example", "https://acme.example/x")];
    assert_eq!(read(&page(FROM, "Sign in to Acme", &["The link expires in 10 minutes."], &two)), None);
    // Whoever carries it has written both anew. The words below are still those of the sender.
    let (a, b) = (format!("https://u1.ct.sendgrid.net/ls/click?upn={T}a"), format!("https://u1.ct.sendgrid.net/ls/click?upn={T}b"));
    let two = [("Sign in", a.as_str()), (to.as_str(), b.as_str())];
    assert_eq!(read(&page(FROM, "Sign in to Acme", &["The link expires in 10 minutes."], &two)).unwrap().to(), a);
}
#[test]
fn only_one_link() {
    let words = ["Please verify your email address."];
    let (a, b) = (format!("https://acme.example/a?token={T}"), format!("https://acme.example/b?token={T}"));
    let of = |links: &[(&str, &str)]| read(&page(FROM, "Verify your email address", &words, links)).map(|p| p.to().to_string());
    assert_eq!(of(&[("Verify email", &a), ("Confirm my account", &b)]), None);
    // The button, the same in words, and with one thing more.
    assert_eq!(of(&[("Verify email", &a), (&a, &a)]), Some(a.clone()));
    assert_eq!(of(&[("Verify email", &a), ("Verify email", &format!("{a}&by=text"))]), Some(a.clone()));
    // "Sign in" in the corner leads nowhere special.
    assert_eq!(of(&[("Sign in", "https://acme.example/login"), ("Verify email", &a)]), Some(a.clone()));
    // Many links, or many words, are no mail for one click.
    let more: Vec<String> = (0..14).map(|n| format!("https://acme.example/{n}")).collect();
    let all: Vec<(&str, &str)> = more.iter().map(|m| ("More", m.as_str())).chain([("Verify email", a.as_str())]).collect();
    assert_eq!(of(&all), None);
    let long = "word ".repeat(400);
    assert_eq!(read(&page(FROM, "Verify your email address", &[&long], &[("Verify email", &a)])), None);
}
#[test]
fn a_code_goes_first() {
    let to = format!("https://acme.example/in?token={T}");
    let l = Letter::read(&page(FROM, "Sign in to Acme", &["Your login code is 482913. It expires in 10 minutes."], &[("Sign in", &to)]));
    assert_eq!((l.code.as_deref(), &l.pass), (Some("482913"), &None));
    assert!(l.blocks.iter().any(|b| matches!(b, Block::Link { to: t, .. } if *t == to)), "it can still be reached");
}
#[test]
fn what_others_wrote_and_what_is_missing() {
    let to = format!("https://acme.example/in?token={T}");
    let m = |body: &str| format!("From: {FROM}\r\nSubject: Verify your email address\r\nContent-Type: text/html\r\n\r\n{body}");
    let a = format!("<p>Please verify your email address.</p><p><a href=\"{to}\">Verify email</a></p>");
    assert!(read(m(&a).as_bytes()).is_some());
    assert_eq!(read(m(&format!("<p>See below</p><blockquote>{a}</blockquote>")).as_bytes()), None);
    assert_eq!(read(m(&format!("<div style=\"display:none\">{a}</div><p>Hello</p>")).as_bytes()), None);
    // The mailbox knows that it does not come from them.
    let forged = format!("Authentication-Results: mx.mail.example; spf=pass; dmarc=fail (p=NONE) header.from=acme.example\r\n{}", m(&a));
    assert_eq!(read(forged.as_bytes()), None);
    assert!(read(forged.replace("=fail", "=pass").as_bytes()).is_some());
    // Cut off in the page: there may be another link. Cut off behind it, in a picture: nothing is missing.
    let long = m(&format!("{a}{}", "<!-- -->".repeat(100)));
    assert_eq!(Letter::read_to(&long.as_bytes()[..600], 600).pass, None);
    let parts = format!("From: {FROM}\r\nSubject: Verify your email address\r\nContent-Type: multipart/related; boundary=B\r\n\r\n--B\r\nContent-Type: text/html\r\n\r\n{a}\r\n--B\r\nContent-Type: image/png\r\n\r\n{}", "A".repeat(900));
    assert!(Letter::read_to(&parts.as_bytes()[..900], 900).pass.is_some());
}
#[test]
fn nothing_writes_it_out() {
    let to = format!("https://acme.example/in?token={T}");
    for m in [
        page(FROM, "Verify your email address", &["Please verify your email address."], &[("Verify email", &to)]),
        plain(FROM, "Verify your email address", &format!("Please verify your email address: {to}")),
    ] {
        let l = Letter::read(&m);
        let p = l.pass.clone().unwrap();
        for s in [format!("{l:?}"), format!("{p:?}"), format!("{:?}", crate::mail::Action::Pass(1, p.clone()))] {
            assert!(!s.contains("token") && !s.contains(&T[..8]) && !s.contains("/in"), "{s}");
        }
    }
}
#[test]
fn a_house_in_short() {
    let of = |h: &str, n| Pass { to: format!("https://{h}/x"), deed: SignIn }.short(n);
    assert_eq!(of("www.acme.example", 26), "acme.example");
    assert_eq!(of("u12345678.ct.sendgrid.net", 20), "…ct.sendgrid.net");
    // What stands in front to deceive is what goes.
    assert_eq!(of("www.bank.example.login.evil.test", 20), "…login.evil.test");
    assert_eq!(of("my-bank-example-secure-login-service.test", 20), "…-login-service.test");
    for n in 4..40 {
        assert!(of("my-bank.example-secure-login-service.test", n).chars().count() <= n);
    }
}
