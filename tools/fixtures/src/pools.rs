//! Value pools. Latin pools only use characters that exist in Windows-1252, so the same rows
//! can be written in every encoding; the Unicode pools are for the multi-script variant.

/// (display name, ASCII form for e-mail addresses).
pub const FIRST: &[(&str, &str)] = &[
    ("Anna", "anna"),
    ("Aram", "aram"),
    ("Lilit", "lilit"),
    ("Davit", "davit"),
    ("José", "jose"),
    ("Zoë", "zoe"),
    ("François", "francois"),
    ("Søren", "soren"),
    ("Mary", "mary"),
    ("James", "james"),
    ("Priya", "priya"),
    ("Chen", "chen"),
    ("Olga", "olga"),
    ("Ahmed", "ahmed"),
    ("Sofia", "sofia"),
    ("Liam", "liam"),
    ("Noah", "noah"),
    ("Emma", "emma"),
    ("Mateo", "mateo"),
    ("Ingrid", "ingrid"),
];

pub const LAST: &[(&str, &str)] = &[
    ("Petrosyan", "petrosyan"),
    ("Harutyunyan", "harutyunyan"),
    ("Smith", "smith"),
    ("Müller", "mueller"),
    ("García", "garcia"),
    ("O'Brien", "obrien"),
    ("Nguyen", "nguyen"),
    ("Kowalski", "kowalski"),
    ("Dubois", "dubois"),
    ("Rossi", "rossi"),
    ("Jensen", "jensen"),
    ("Silva", "silva"),
    ("Tanaka", "tanaka"),
    ("Novak", "novak"),
    ("Brown", "brown"),
    ("Sargsyan", "sargsyan"),
];

pub const COMPANY: &[&str] = &[
    "Ararat Trading",
    "Northwind",
    "Contoso",
    "Blue Fin Capital",
    "Café Lumière",
    "Kessler & Söhne",
    "Pinewood Holdings",
    "Sevan Logistics",
];

pub const COMPANY_SUFFIX: &[&str] = &["Ltd", "LLC", "GmbH", "S.A.", "Inc."];

pub const SYMBOLS: &[&str] = &[
    "AAPL", "MSFT", "GOOG", "AMZN", "NVDA", "TSLA", "META", "BRK.B", "JPM", "V", "XOM", "KO",
    "PEP", "SAP", "ASML", "NESN", "SHEL", "BP.L", "7203.T", "EURUSD", "GBPUSD", "USDAMD",
];

pub const CURRENCIES: &[&str] = &[
    "USD", "USD", "USD", "EUR", "EUR", "GBP", "AMD", "JPY", "CHF",
];

pub const STATUS: &[&str] = &[
    "FILLED",
    "FILLED",
    "FILLED",
    "PARTIAL",
    "CANCELLED",
    "PENDING",
    "REJECTED",
];

pub const COUNTRIES: &[&str] = &[
    "AM", "US", "DE", "FR", "GB", "NL", "JP", "CH", "ES", "IT", "PL",
];

pub const DOMAINS: &[&str] = &["example.com", "example.org", "example.net", "test.example"];

pub const TAGS: &[&str] = &[
    "vip",
    "priority",
    "manual-review",
    "eod",
    "fx",
    "retry",
    "api",
    "batch",
];

/// Note words. Must never contain "needle" (needle counts in manifests rely on it).
pub const WORDS: &[&str] = &[
    "order",
    "booked",
    "via",
    "desk",
    "client",
    "requested",
    "partial",
    "fill",
    "settlement",
    "pending",
    "confirmed",
    "margin",
    "call",
    "reviewed",
    "by",
    "ops",
    "limit",
    "price",
    "adjusted",
    "after",
    "market",
    "close",
    "duplicate",
    "check",
    "passed",
    "fee",
    "waived",
    "€",
    "refund",
    "issued",
    "to",
    "account",
    "spread",
    "too",
    "wide",
    "retry",
    "scheduled",
    "überprüft",
    "señal",
    "naïve",
    "test",
    "case",
];

/// Multi-script pools for `unicode.csv` (not representable in Windows-1252).
pub const UNI_NAMES: &[&str] = &[
    "Արամ Պետրոսյան",
    "Լիլիթ Սարգսյան",
    "Ольга Иванова",
    "Дмитрий Смирнов",
    "山田 太郎",
    "王 芳",
    "Γιώργος Παπαδόπουλος",
    "محمد علي",
    "Zoë Ångström",
];

pub const UNI_WORDS: &[&str] = &[
    "պատվեր",
    "հաստատված",
    "заказ",
    "подтверждён",
    "注文",
    "確認済み",
    "订单",
    "παραγγελία",
    "طلب",
    "🚀",
    "✅",
    "€",
    "naïve",
    "café",
];
