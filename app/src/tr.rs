//! Turkish interface text and date formatting. Apple Mail's own Turkish
//! labels (macOS Mail Türkçe) are used wherever they exist.

use chrono::{DateTime, Datelike, Local, Timelike, Utc};

pub const APP_NAME: &str = "noirMail";

// Sidebar
pub const FAVORITES: &str = "Gözdeler";
pub const ALL_INBOXES: &str = "Tüm Gelen Kutuları";
pub const INBOX: &str = "Gelen Kutusu";
pub const DRAFTS: &str = "Taslaklar";
pub const SENT: &str = "Gönderilenler";
pub const JUNK: &str = "Önemsiz";
pub const TRASH: &str = "Çöp Sepeti";
pub const ARCHIVE: &str = "Arşiv";
pub const FLAGGED: &str = "Bayraklı";
pub const ADD_ACCOUNT: &str = "Hesap Ekle…";

// List
pub const CHECKING: &str = "Posta denetleniyor…";
pub const NO_MESSAGES: &str = "İleti Yok";
pub const NO_RESULTS: &str = "Sonuç Yok";
pub const NO_SELECTION: &str = "Seçili İleti Yok";
pub const SEARCH: &str = "Ara";

pub fn message_count(total: u64, unread: u64) -> String {
    if unread > 0 {
        format!("{total} ileti, {unread} okunmamış")
    } else {
        format!("{total} ileti")
    }
}

pub fn list_failed(error: &str) -> String {
    format!("Posta yüklenemedi ({error}).")
}

pub fn some_accounts_failed(error: &str) -> String {
    format!("Bazı hesaplar denetlenemedi: {error}")
}

pub fn message_failed(error: &str) -> String {
    format!("Bu ileti açılamadı ({error}).")
}

// Reader
pub const TO: &str = "Kime:";
pub const DATE: &str = "Tarih:";
pub const HIDE_SIDEBAR: &str = "Kenar Çubuğunu Gizle";
pub const SHOW_SIDEBAR: &str = "Kenar Çubuğunu Göster";
pub const LOADING_REMOTE: &str = "Uzak içerik yükleniyor…";
pub const REMOTE_SOME_FAILED: &str = "Uzak içeriğin bir kısmı yüklenemedi.";
pub const CHOOSE: &str = "Seç";
pub const CHOOSE_PHOTO: &str = "Fotoğraf Seç…";
pub const REMOVE_PHOTO: &str = "Fotoğrafı Kaldır";

pub fn photo_failed(error: &crate::photos::PhotoError) -> String {
    use crate::photos::PhotoError::*;
    match error {
        TooLarge => "Fotoğraf çok büyük (en fazla 10 MB).".into(),
        NotAnImage => "Bu dosya bir resim değil (PNG, JPEG, GIF, WebP veya BMP olmalı).".into(),
        Unreadable => "Dosya okunamadı.".into(),
        Unwritable => "Fotoğraf kaydedilemedi.".into(),
    }
}

pub const PGP_ON: &str = "Şifreli";
pub const PGP_OFF: &str = "Şifresiz";
pub const PGP_LOCK_ON: &str = "İleti şifreli gönderilecek. Şifresiz göndermek için tıklayın.";
pub const PGP_LOCK_OFF: &str = "İleti şifresiz gönderilecek. Şifrelemek için tıklayın.";
pub const PGP_LOCK_MISSING: &str = "Şifrelemek için her alıcının PGP anahtarı gerekir.";
pub const PGP_NOTE_ON: &str = "Bu ileti PGP ile şifrelenecek. Konu satırı şifrelenmez.";
pub const PGP_NOTE_ON_UNVERIFIED: &str = "Bu ileti PGP ile şifrelenecek; bazı anahtarlar doğrulanmamış. Konu satırı şifrelenmez.";
pub const PGP_NOTE_OFF: &str = "Tüm alıcıların anahtarı var, ama ileti şifresiz gönderilecek.";
pub const PGP_SEND_ENCRYPTED: &str = "Şifreli Gönder";

pub fn pgp_missing(emails: &str) -> String {
    format!("Şifrelenemez: {emails} için PGP anahtarı yok.")
}

pub const MODE_READER: &str = "Okuma";
pub const MODE_ORIGINAL: &str = "Orijinal";
pub const MODE_PLAIN: &str = "Düz Metin";

pub const SEARCH_RESULTS: &str = "Arama Sonuçları";
pub const CC: &str = "Cc:";
pub const BCC: &str = "Bcc:";
pub const MAILING_LIST: &str = "Bu ileti bir e-posta listesinden geldi.";
pub const REMOTE_BLOCKED: &str = "Bu iletideki uzak içerik gizliliğinizi korumak için engellendi.";
pub const LOAD_REMOTE: &str = "Uzak İçeriği Yükle";

// Toolbar / actions
pub const NEW_MESSAGE: &str = "Yeni İleti";
pub const GET_MAIL: &str = "Postayı Al";
pub const REPLY: &str = "Yanıtla";
pub const REPLY_ALL: &str = "Tümünü Yanıtla";
pub const FORWARD: &str = "Yönlendir";
pub const DELETE: &str = "Sil";
pub const ARCHIVE_ACTION: &str = "Arşivle";
pub const JUNK_ACTION: &str = "Önemsiz";
pub const FLAG: &str = "Bayrak";

// Compose
pub const SUBJECT: &str = "Konu:";
pub const FROM: &str = "Kimden:";
pub const SEND: &str = "Gönder";
pub const CANCEL: &str = "Vazgeç";
pub const REPLY_PREFIX: &str = "Ynt: ";
pub const FORWARD_PREFIX: &str = "İlt: ";
pub const FORWARDED_HEADER: &str = "Yönlendirilen ileti başlangıcı:";
pub const NEEDS_RECIPIENT: &str = "En az bir alıcı girin.";

pub fn send_failed(error: &str) -> String {
    if error == "pgp_missing_key" {
        return "Bir alıcının PGP anahtarı artık bulunamıyor; ileti gönderilmedi.".into();
    }
    if error.starts_with("pgp_") {
        return format!("İleti şifrelenemedi, gönderilmedi ({error}).");
    }
    format!("İleti gönderilemedi ({error}).")
}

pub fn wrote(date: &str, name: &str) -> String {
    format!("{date} tarihinde {name} şunu yazdı:")
}

// Account setup
pub const WELCOME_TITLE: &str = "noirMail'e Hoş Geldiniz";
pub const WELCOME_BODY: &str = "Başlamak için bir posta hesabı sağlayıcısı seçin.";
pub const CHOOSE_PROVIDER: &str = "Mail hesabı sağlayıcısını seçin…";
pub const OTHER_ACCOUNT: &str = "Diğer Mail Hesabı…";
pub const BACK: &str = "Geri";
pub const SIGN_IN: &str = "Giriş Yap";
pub const ADD_MAIL_ACCOUNT: &str = "Mail Hesabı Ekle";
pub const ADD_ACCOUNT_BODY: &str = "Başlamak için aşağıdaki bilgileri girin:";
pub const NAME: &str = "Ad:";
pub const EMAIL: &str = "E-posta Adresi:";
pub const PASSWORD: &str = "Parola:";
pub const USERNAME: &str = "Kullanıcı Adı:";
pub const INCOMING_SERVER: &str = "Gelen Posta Sunucusu:";
pub const OUTGOING_SERVER: &str = "Giden Posta Sunucusu:";
pub const VERIFYING: &str = "Hesap adı veya parola doğrulanıyor…";
pub const SAVING: &str = "Hesap kaydediliyor…";
pub const NAME_PLACEHOLDER: &str = "Ad Soyad";
pub const EMAIL_PLACEHOLDER: &str = "ad@ornek.com";
pub const PASSWORD_PLACEHOLDER: &str = "Gerekli";
pub const AUTO: &str = "Otomatik";
pub const INVALID_EMAIL: &str = "Geçerli bir e-posta adresi girin.";
pub const NEEDS_PASSWORD: &str = "Parolayı girin.";
pub const INVALID_SERVER: &str = "Sunucu adı geçersiz. Yalnızca sunucu adını ve gerekirse :port yazın (ör. imap.ornek.com:993).";
pub const NEEDS_SERVERS: &str = "Bu adres için sunucu ayarları bulunamadı. Gelen ve giden posta sunucularını girin.";
pub const KEYRING_FAILED: &str = "Parola sistem anahtarlığına kaydedilemedi. Anahtarlığın kilidini açıp yeniden deneyin.";
pub const SAVE_FAILED: &str = "Hesap kaydedilemedi.";
pub const OAUTH_SOON: &str = "Bu sağlayıcının tarayıcıyla giriş özelliği henüz hazır değil. Şimdilik uygulama parolasıyla “Diğer Mail Hesabı” üzerinden ekleyebilirsiniz.";

pub fn verify_failed(code: &str) -> String {
    let reason = match code {
        "imap_auth_failed" | "imap_login_failed" | "auth_failed" => {
            "Kullanıcı adı veya parola yanlış."
        }
        "imap_connect_failed" | "imap_tls_failed" | "network_unavailable" | "dns_failed" => {
            "Sunucuya bağlanılamadı. Sunucu adını ve kapıyı denetleyin."
        }
        "imap_timeout" | "timeout" => "Sunucu zamanında yanıt vermedi.",
        _ => "",
    };
    if reason.is_empty() {
        format!("Hesap doğrulanamadı ({code}).")
    } else {
        reason.to_owned()
    }
}

// Dates
const MONTHS: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
    "Kasım", "Aralık",
];
const WEEKDAYS: [&str; 7] = [
    "Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar",
];

/// Apple Mail's list date in Turkish: time today, "Dün", weekday this week,
/// else `d.MM.yyyy`.
pub fn list_date(date: DateTime<Utc>) -> String {
    let local = date.with_timezone(&Local);
    let today = Local::now().date_naive();
    let day = local.date_naive();
    match (today - day).num_days() {
        0 => format!("{:02}:{:02}", local.hour(), local.minute()),
        1 => "Dün".into(),
        2..=6 => WEEKDAYS[local.weekday().num_days_from_monday() as usize].into(),
        _ => format!("{}.{:02}.{}", local.day(), local.month(), local.year()),
    }
}

/// The viewer header's date: `16 Aralık 2026 14:05`.
pub fn full_date(date: DateTime<Utc>) -> String {
    let local = date.with_timezone(&Local);
    format!(
        "{} {} {} {:02}:{:02}",
        local.day(),
        MONTHS[local.month0() as usize],
        local.year(),
        local.hour(),
        local.minute()
    )
}

// ----- Settings -------------------------------------------------------------

pub const SETTINGS: &str = "Ayarlar";
pub const SETTINGS_TOOLTIP: &str = "Ayarlar (Ctrl+,)";
pub const PANE_GENERAL: &str = "Genel";
pub const PANE_ACCOUNTS: &str = "Hesaplar";
pub const PANE_READING: &str = "Okuma";
pub const PANE_COMPOSING: &str = "Yazma";
pub const PANE_ENCRYPTION: &str = "Şifreleme";
pub const PANE_SHORTCUTS: &str = "Kısayollar";

pub const APPEARANCE: &str = "Görünüm";
pub const LOOK_SYSTEM: &str = "Sistem";
pub const LOOK_LIGHT: &str = "Açık";
pub const LOOK_DARK: &str = "Koyu";
pub const APPEARANCE_NOTE: &str = "Sistem, masaüstünün açık ya da koyu temasını izler.";
pub const NEW_MAIL_CHECK: &str = "Yeni postayı denetle";
pub const NEW_MAIL_EVERY: &str = "2 dakikada bir ve Ctrl+Shift+N ile";
pub const VERSION: &str = "Sürüm";
pub const DATA_FOLDER: &str = "Veriler";
pub const DATA_FOLDER_NOTE: &str =
    "Hesaplar, önbellek ve tercihler noirMail'in kendi klasörlerinde tutulur. Parolalar sistem anahtarlığındadır.";

pub const ACCOUNT_DESCRIPTION: &str = "Açıklama";
pub const ACCOUNT_DESCRIPTION_HINT: &str = "Kenar çubuğunda görünen ad";
pub const ACCOUNT_NAME: &str = "Ad Soyad";
pub const ACCOUNT_NAME_HINT: &str = "Gönderdiğiniz iletilerin Kimden satırında görünür";
pub const ACCOUNT_ADDRESS: &str = "E-posta adresi";
pub const ACCOUNT_INCOMING: &str = "Gelen posta sunucusu";
pub const ACCOUNT_OUTGOING: &str = "Giden posta sunucusu";
pub const ACCOUNT_TYPE: &str = "Hesap türü";
pub const ADD_ACCOUNT_ELLIPSIS: &str = "Hesap Ekle…";
pub const REMOVE_ACCOUNT_ELLIPSIS: &str = "Hesabı Kaldır…";
pub const REMOVE_ACCOUNT: &str = "Hesabı Kaldır";
pub const SAVE: &str = "Kaydet";
pub const SAVED: &str = "Kaydedildi.";
pub const NO_ACCOUNTS: &str = "Henüz hesap yok.";
pub const REMOVE_FAILED_KEYRING: &str =
    "Kayıtlı parola anahtarlıktan silinemedi; hesap kaldırılmadı. Anahtarlığın açık olduğundan emin olup yeniden deneyin.";

pub fn remove_question(email: &str) -> String {
    format!("{email} kaldırılsın mı?")
}
pub const REMOVE_EXPLAIN: &str =
    "Hesap noirMail'den kaldırılır, kayıtlı parolası anahtarlıktan silinir ve önbelleği temizlenir. Sunucudaki iletilere dokunulmaz.";

pub const DEFAULT_VIEW: &str = "İletileri göster";
pub const DEFAULT_VIEW_NOTE: &str = "Okuyucu, iletinin metnini sade bir düzende gösterir; Orijinal, gönderenin tasarımını korur.";
pub const TEXT_SIZE: &str = "Metin boyutu";
pub const TEXT_SMALLER: &str = "Küçült";
pub const TEXT_BIGGER: &str = "Büyüt";
pub const RESET: &str = "Sıfırla";
pub const TEXT_SAMPLE: &str = "Merhaba, toplantı notlarını ekte bulabilirsiniz.";
pub const REMOTE_CONTENT: &str = "Uzak içerik";
pub const REMOTE_CONTENT_NOTE: &str =
    "Uzak resimler her zaman engellenir; bir iletide \"Uzak İçeriği Yükle\" dediğinizde yalnızca o ileti için yüklenir. Yüklendiklerinde gönderen, iletiyi açtığınızı ve IP adresinizi görebilir.";
pub const REMOTE_CONTENT_ALWAYS_ASK: &str = "Her iletide sor";
pub const KEY_CLOSE_WHERE: &str = "Pencereyi kapat (yeni ileti, Ayarlar)";

pub const SIGNATURE: &str = "İmza";
pub const SIGNATURE_NOTE: &str = "Yeni iletilerin ve yanıtların sonuna \"-- \" ayıracından sonra eklenir.";
pub const SEND_SHORTCUT: &str = "Gönder";

pub const ENCRYPT_BY_DEFAULT: &str = "Varsayılan olarak şifrele";
pub const ENCRYPT_BY_DEFAULT_NOTE: &str =
    "Tüm alıcıların anahtarı varsa ileti şifreli gönderilir. Her iletide kilit düğmesiyle değiştirebilirsiniz.";
pub const KEYRING: &str = "Anahtarlık";
pub const KEYRING_NOTE: &str =
    "noirMail sistemdeki GnuPG anahtarlığını (~/.gnupg) kullanır: alıcıların ortak anahtarları buradan okunur. Anahtarları Kleopatra, Seahorse ya da gpg ile yönetin. noirMail gizli anahtarlarınızı okumaz, kopyalamaz ve değiştirmez; anahtarları internetten de indirmez.";
pub const KEYRING_UNAVAILABLE: &str = "GnuPG bulunamadı. Şifreli göndermek için gnupg paketini kurun.";
pub const YOUR_KEYS: &str = "Hesaplarınızın anahtarları";
pub const YOUR_KEYS_NOTE: &str = "Şifreli gönderdiğiniz iletileri sonradan okuyabilmeniz için kendi anahtarınız da alıcılara eklenir.";
pub const KEY_MISSING: &str = "Bu adres için anahtar yok";
pub const KEY_VERIFIED: &str = "Doğrulanmış";
pub const KEY_UNVERIFIED: &str = "Doğrulanmamış";
pub const CHECK_AGAIN: &str = "Yeniden Denetle";

pub const SHORTCUTS_NOTE: &str = "Kısayollar ana pencerede iletiler listesindeyken çalışır.";
pub const KEY_NEW_MESSAGE: &str = "Yeni ileti";
pub const KEY_REPLY: &str = "Yanıtla";
pub const KEY_REPLY_ALL: &str = "Tümünü yanıtla";
pub const KEY_FORWARD: &str = "İlet";
pub const KEY_ARCHIVE: &str = "Arşivle";
pub const KEY_DELETE: &str = "Sil";
pub const KEY_JUNK: &str = "Gereksiz olarak işaretle";
pub const KEY_READ: &str = "Okundu / okunmadı";
pub const KEY_FLAG: &str = "Bayrak koy / kaldır";
pub const KEY_GET_MAIL: &str = "Yeni postayı al";
pub const KEY_FIND: &str = "İletilerde ara";
pub const KEY_SIDEBAR: &str = "Kenar çubuğunu göster / gizle";
pub const KEY_MOVE: &str = "Önceki / sonraki ileti";
pub const KEY_SETTINGS: &str = "Ayarlar";
pub const KEY_OPEN: &str = "İletiyi ayrı pencerede aç";
pub const KEY_TEXT_SIZE: &str = "Metni büyüt / küçült / gerçek boyut";
pub const KEY_PANES: &str = "Ayarlar'da sonraki / önceki bölüm";
pub const KEY_SEND: &str = "Gönder (yeni ileti penceresinde)";
pub const KEYS_CHECKING: &str = "Anahtarlar denetleniyor…";

// ----- Reading encrypted mail ---------------------------------------------------

pub const PGP_ENCRYPTED: &str = "Bu ileti şifreli.";
pub const PGP_ENCRYPTED_NOTE: &str =
    "Okumak için anahtarınızla çözün; GnuPG parolanızı kendi penceresinde sorabilir. Çözülen metin kaydedilmez.";
pub const PGP_DECRYPT: &str = "Şifreyi Çöz";
pub const PGP_DECRYPTING: &str = "Çözülüyor…";
pub const PGP_OPENED: &str = "Şifresi çözüldü";
pub const PGP_NO_SECRET_KEY: &str = "Bu iletiyi çözecek gizli anahtar anahtarlığınızda yok.";
pub const PGP_NOT_PROTECTED: &str =
    "İleti bütünlük koruması taşımıyor; yolda değiştirilmiş olabileceği için gösterilmedi.";
pub const PGP_PART_UNAVAILABLE: &str = "İletinin şifreli bölümü alınamadı. Bağlantınızı denetleyip yeniden deneyin.";
pub const PGP_INVALID: &str = "İleti beklenmeyen bir biçimde şifrelenmiş; güvenlik için çözülmedi.";
pub const PGP_DECRYPT_FAILED: &str = "Şifre çözülemedi. Parola penceresini kapattıysanız yeniden deneyin.";
pub const PGP_SIG_BAD: &str = "İmza GEÇERSİZ: ileti imzalandıktan sonra değiştirilmiş.";
pub const PGP_SIG_UNKNOWN: &str = "İmzalı, ama imzalayanın anahtarı anahtarlığınızda yok; imza denetlenemedi.";
pub const PGP_SIG_EXPIRED: &str = "İmzalayanın anahtarının süresi dolmuş.";
pub const PGP_SIG_REVOKED: &str = "İmzalayanın anahtarı iptal edilmiş; bu imzaya güvenmeyin.";
pub const PGP_SIG_NONE: &str = "İmzasız: gönderenin kim olduğu doğrulanamaz.";

pub fn pgp_signed_by(signer: &str, verified: bool) -> String {
    if verified {
        format!("İmzalayan: {signer} (doğrulanmış anahtar)")
    } else {
        format!("İmzalayan: {signer} (anahtar doğrulanmamış)")
    }
}

// ----- Sending ------------------------------------------------------------------

pub const SENDING: &str = "Gönderiliyor…";
pub const SENT_DONE: &str = "İleti gönderildi";
pub const UNDOING: &str = "Geri alınıyor…";
pub const UNDO_SEND: &str = "Geri Al";
pub const REOPEN_MESSAGE: &str = "İletiyi Aç";
pub const SEND_CANCELLED: &str = "Gönderim durduruldu";
pub const NO_SUBJECT: &str = "(Konu yok)";
pub const CLOSE: &str = "Kapat";
pub const KEY_UNDO_SEND: &str = "Gönderimi geri al";

pub fn sending_in(seconds: u64) -> String {
    format!("{seconds} sn içinde gönderilecek")
}
