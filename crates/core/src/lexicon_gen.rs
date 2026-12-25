//! Bộ sinh dữ liệu tĩnh `crates/core/data/lexicon_v1.bin` từ luật Telex hiện tại (`Word`).
//! Chạy tường minh khi cập nhật luật Telex hoặc danh sách cụm từ:
//! `cargo test -p cua-core generate_static_lexicon -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};

use crate::lexicon::{
    CTX_NONE, CTX_NUM, CTX_VOCAB_START, FLAG_AMBIGUOUS, FLAG_EN, FLAG_GENERIC_LEFT, FLAG_NEUTRAL,
    FLAG_VI, HEADER_LEN, HINT_CONTEXT_DEFER, HINT_PREFER_RAW, Lexicon, MAGIC, RULES_REV, VERSION,
    pack_ascii,
};
use crate::word::Word;

/// Danh sách từ `GenericLeft` theo Spec 2.3 (`NUM` có ID riêng `CTX_NUM = 2`).
const GENERIC_LEFT: &[&str] = &[
    "một", "cái", "các", "những", "vài", "mấy", "này", "đó", "có", "là",
];

/// Từ điển Việt cốt lõi (chữ thường NFC) làm anchor ngữ cảnh & cụm từ.
const VI_ANCHORS: &[&str] = &[
    "anh", "bán", "bánh", "bằng", "báo", "bé", "biết", "bố", "bỏ", "cá", "các", "cái", "cảm",
    "cần", "châu", "chạy", "chim", "cho", "chọn", "chơi", "chưa", "chữ", "con", "có", "cột",
    "của", "dây", "dùng", "đã", "đang", "đeo", "để", "đi", "định", "đọc", "đó", "đông", "đơn",
    "được", "em", "gì", "giá", "giận", "hàm", "hay", "học", "khai", "khi", "không", "kì", "kỳ",
    "là", "lại", "làm", "lên", "mã", "mập", "mấy", "mới", "một", "mua", "muốn", "này", "nói",
    "nhà", "nhiều", "những", "nước", "ở", "phớt", "qua", "ra", "sau", "sẽ", "tạo", "tay", "tên",
    "thấy", "thắt", "tiếng", "tiền", "tôi", "trong", "trộm", "từ", "uống", "vài", "vãi", "về",
    "vị", "viết", "xạo", "xe", "xem", "xin", "xuống", "ăn", "ngủ", "nghĩa", "nha", "nữa", "rồi",
    "đâu", "sao", "quá", "vậy", "thế", "đúng", "luôn", "chứ", "kìa", "nửa", "chục", "mỗi", "trị",
    "cay",
];

/// Tập từ tiếng Anh / dev / tài chính đặc hiệu làm `StrongEn` anchor (không chứa teencode/tiếng cười).
const EN_ANCHORS: &[&str] = &[
    "abort", "abstract", "access", "account", "action", "active", "adapter", "add", "address",
    "admin", "after", "agent", "alert", "algorithm", "alias", "align", "all", "allow", "almost",
    "already", "also", "always", "amount", "analysis", "anchor", "and", "angle", "another",
    "answer", "any", "api", "app", "append", "apply", "approach", "approve", "arg", "args",
    "around", "array", "arrow", "article", "ascii", "ask", "aspect", "assert", "asset", "assign",
    "assume", "async", "attach", "attempt", "auth", "author", "auto", "available", "average",
    "avoid", "await", "back", "backend", "backup", "balance", "batch", "because", "become",
    "before", "begin", "behind", "below", "bench", "benchmark", "between", "beyond", "bias",
    "big", "bin", "binary", "bind", "bit", "black", "blank", "block", "blog", "blue", "board",
    "body", "bold", "book", "bool", "boolean", "boost", "boot", "border", "both", "bottom",
    "bound", "branch", "break", "bridge", "brief", "bring", "broad", "broken", "broker",
    "browser", "bucket", "budget", "buffer", "bug", "build", "bulk", "bump", "bundle", "button",
    "byte", "bytes", "cache", "call", "callback", "cancel", "candidate", "cap", "capacity",
    "capture", "card", "cargo", "caret", "carry", "case", "cash", "catch", "category", "cause",
    "cell", "center", "certain", "chain", "chance", "change", "channel", "chapter", "charge",
    "chart", "chat", "check", "chrome", "chunk", "circle", "claim", "class", "clean", "clear",
    "cli", "click", "client", "clip", "clock", "clone", "close", "cloud", "cloudflare", "cluster",
    "cmd", "code", "codec", "codex", "coding", "cold", "collect", "color", "column", "combine",
    "come", "command", "comment", "commit", "common", "compact", "compare", "compile", "complete",
    "complex", "compose", "compress", "compute", "concat", "concept", "condition", "config",
    "confirm", "conflict", "connect", "console", "const", "constant", "construct", "container",
    "contain", "content", "context", "continue", "contract", "contrast", "control", "convert",
    "cookie", "copy", "core", "core47", "correct", "could", "count", "counter", "couple", "course", "cover",
    "cpu", "crash", "crate", "create", "credit", "critical", "cron", "cross", "crypto", "css",
    "ctrl", "current", "cursor", "curve", "custom", "customer", "cut", "cycle", "daily", "dark",
    "dart", "data", "database", "date", "dead", "deal", "debug", "decay", "decide", "decision",
    "deck", "declare", "decode", "decrease", "deep", "default", "defer", "define", "delay",
    "delete", "deliver", "delta", "demand", "demo", "deny", "depend", "deploy", "depth", "derive",
    "describe", "design", "desktop", "detail", "detect", "dev", "develop", "device", "dialog",
    "dict", "diff", "differ", "digital", "digit", "direct", "disable", "discard", "discover",
    "disk", "dispatch", "display", "distance", "distinct", "divide", "docker", "document", "dom",
    "domain", "done", "dot", "double", "down", "download", "draft", "drag", "draw", "drift",
    "drive", "driver", "drop", "dual", "dump", "during", "dynamic", "each", "early", "easy",
    "echo", "edge", "edit", "editor", "effect", "effort", "either", "elastic", "element", "else",
    "email", "embed", "emit", "empty", "enable", "encode", "encrypt", "end", "endpoint", "engine",
    "english", "enhance", "enough", "ensure", "enter", "entire", "entry", "enum", "env",
    "environment", "equal", "equity", "err", "error", "escape", "estimate", "eval", "evaluate",
    "even", "event", "ever", "every", "exact", "example", "excel", "except", "exchange",
    "exclude", "exec", "execute", "exist", "exit", "expand", "expect", "expert", "explain",
    "explicit", "explore", "export", "expose", "express", "extend", "extension", "external",
    "extra", "extract", "extreme", "face", "fact", "factor", "factory", "fail", "failure",
    "fallback", "false", "fast", "fatal", "fault", "feature", "feed", "feedback", "fetch", "few",
    "field", "figure", "file", "fill", "filter", "final", "finance", "find", "fine", "finish",
    "fire", "first", "fix", "fixture", "flag", "flash", "flat", "flip", "float", "flow", "flush",
    "fn", "focus", "fold", "folder", "follow", "font", "for", "force", "forecast", "fork", "form",
    "formal", "format", "former", "formula", "forward", "found", "frame", "framework", "free",
    "freeze", "fresh", "from", "front", "frontend", "full", "func", "function", "fund", "further",
    "future", "gain", "game", "gap", "gate", "gateway", "gather", "gauge", "gear", "gen",
    "general", "generate", "generic", "get", "git", "github", "give", "given", "global", "go",
    "goal", "golang", "good", "google", "grab", "grade", "graph", "gray", "great", "green",
    "grey", "grid", "gross", "ground", "group", "grow", "growth", "guard", "guess", "guest",
    "guide", "hack", "half", "halt", "hand", "handle", "handler", "hang", "happen", "hard",
    "hardware", "hash", "have", "head", "header", "health", "heap", "heavy", "hedge", "height",
    "held", "hello", "help", "hence", "here", "hermes", "hidden", "hide", "high", "higher", "highlight",
    "hint", "history", "hit", "hold", "holder", "home", "hook", "hope", "hot", "hour", "however",
    "html", "http", "https", "hub", "huge", "hybrid", "icon", "id", "idea", "ideal", "identify",
    "idle", "ignore", "image", "immediate", "impact", "impl", "implement", "imply", "import",
    "improve", "inbox", "include", "income", "increase", "indeed", "index", "indicate", "infer",
    "info", "inform", "ingress", "init", "initial", "inject", "inline", "inner", "input",
    "insert", "inside", "inspect", "install", "instance", "instant", "instead", "int", "integer",
    "integrate", "integrity", "intel", "intent", "interact", "interest", "interface", "internal",
    "internet", "interval", "into", "intro", "invalid", "invest", "invoke", "io", "ip", "isolate",
    "issue", "it", "item", "its", "itself", "java", "javascript", "job", "join", "joint", "js",
    "json", "jump", "just", "keep", "kernel", "key", "keyboard", "keyof", "kill", "kind", "kit",
    "know", "known", "kotlin", "lab", "label", "lack", "land", "lane", "language", "large",
    "late", "latency", "later", "latest", "launch", "layer", "layout", "lazy", "lead", "leader",
    "leaf", "leak", "lean", "learn", "least", "leave", "left", "legacy", "len", "length", "less",
    "let", "letter", "level", "lib", "library", "license", "life", "lifetime", "lift", "light",
    "like", "likely", "limit", "line", "linear", "link", "linux", "listen", "literal", "little",
    "live", "load", "local", "locate", "lock", "log", "logger", "logic", "login", "logo",
    "logout", "long", "look", "lookup", "loop", "loose", "loss", "lot", "lower", "machine",
    "macos", "macro", "magic", "mail", "main", "maintain", "major", "make", "manage", "manager",
    "manual", "many", "map", "margin", "mark", "market", "mask", "mass", "master", "match",
    "math", "matrix", "matter", "maximum", "maybe", "mean", "measure", "media", "medium", "meet",
    "member", "memo", "memory", "menu", "merge", "mess", "message", "meta", "metadata", "meter",
    "method", "metric", "micro", "middle", "might", "migrate", "mild", "min", "mind", "minimal",
    "minimum", "minor", "minus", "minute", "mirror", "miss", "missing", "mistake", "mixed",
    "mobile", "mock", "mod", "mode", "model", "modern", "modify", "module", "moment", "money",
    "monitor", "month", "more", "mostly", "motion", "mount", "mouse", "move", "much", "multi",
    "multiple", "mut", "mutex", "mutual", "my", "name", "narrow", "native", "natural", "navigate",
    "near", "nearly", "necessary", "need", "negative", "nested", "net", "network", "neutral",
    "never", "new", "news", "next", "nice", "nil", "no", "node", "noise", "nominal", "none",
    "norm", "normal", "not", "note", "nothing", "notice", "notify", "notion", "npm", "null",
    "number", "numeric", "object", "observe", "obtain", "obvious", "occur", "odd", "odds", "off",
    "offer", "office", "official", "offline", "offset", "often", "old", "omit", "on", "once",
    "one", "ongoing", "online", "only", "onto", "open", "openai", "operate", "opinion", "opt",
    "option", "optional", "order", "origin", "original", "other", "otherwise", "our", "out",
    "outcome", "outer", "outline", "output", "outside", "over", "overall", "overflow", "overhead",
    "overlap", "override", "owner", "pack", "package", "packet", "pad", "page", "paid", "paint",
    "pair", "panel", "panic", "paper", "param", "parent", "parse", "parser", "part", "partial",
    "pass", "passive", "paste", "patch", "path", "pattern", "pause", "pay", "payload", "payment",
    "peak", "pending", "percent", "perfect", "perform", "perhaps", "period", "permanent",
    "permission", "permit", "persist", "person", "personal", "phase", "phone", "photo", "phrase",
    "pick", "piece", "pin", "ping", "pipe", "pipeline", "pixel", "place", "plain", "plan",
    "plane", "platform", "play", "player", "please", "plot", "plug", "plugin", "plus", "pod",
    "point", "pointer", "policy", "poll", "pool", "pop", "popup", "port", "portable", "portal",
    "portion", "position", "positive", "possible", "postgres", "postgresql", "potential", "power",
    "practice", "predict", "prefer", "prefix", "premium", "prepare", "presence", "present",
    "press", "pressure", "pretty", "prevent", "previous", "price", "primary", "prime",
    "primitive", "print", "prior", "priority", "privacy", "private", "pro", "probable", "probe",
    "problem", "proc", "proceed", "process", "produce", "product", "profile", "profit", "program",
    "progress", "project", "promise", "promote", "prompt", "proof", "prop", "proper", "property",
    "proposal", "propose", "protect", "protected", "proto", "protocol", "prove", "provide",
    "provider", "proxy", "pub", "public", "publish", "pull", "pulse", "pure", "purpose", "push",
    "put", "python", "quality", "quantity", "quarter", "query", "question", "queue", "quick",
    "quiet", "quit", "quite", "quote", "race", "radio", "raise", "ram", "random", "range", "rank",
    "rapid", "rare", "rate", "rather", "ratio", "raw", "reach", "react", "reaction", "read",
    "reader", "readonly", "ready", "real", "reality", "realize", "really", "reason", "rebase",
    "rebuild", "recall", "receive", "recent", "record", "recover", "red", "redis", "reduce",
    "refer", "reference", "reflect", "refresh", "refuse", "regard", "region", "register",
    "regular", "reject", "relate", "relation", "relative", "relax", "release", "relevant",
    "reliable", "reload", "rely", "remain", "remark", "remember", "remind", "remote", "remove",
    "rename", "render", "repair", "repeat", "replace", "replica", "reply", "repo", "report",
    "request", "require", "research", "reserve", "reset", "resize", "resolve", "resource",
    "respect", "respond", "response", "restore", "restrict", "result", "resume", "retain",
    "retire", "retry", "return", "reveal", "revenue", "reverse", "review", "revise", "reward",
    "rich", "right", "rigid", "ring", "rise", "risk", "road", "robot", "role", "roll", "rollback",
    "root", "rotate", "rough", "round", "route", "router", "routine", "rule", "run", "runner",
    "runtime", "safe", "safety", "said", "sale", "salt", "same", "sample", "sandbox", "save",
    "saving", "scale", "scan", "scatter", "scene", "schedule", "schema", "scheme", "scope",
    "score", "scratch", "screen", "script", "scroll", "search", "second", "secret", "section",
    "sector", "secure", "security", "seed", "seek", "segment", "select", "self", "sell", "send",
    "senior", "sense", "sequence", "serial", "series", "serve", "server", "service", "session",
    "set", "setting", "settle", "setup", "several", "shadow", "shallow", "shape", "shard",
    "share", "sharp", "sheet", "shell", "shift", "ship", "short", "shot", "should", "show",
    "shrink", "shut", "side", "sign", "signal", "signature", "signup", "silent", "similar",
    "simple", "simply", "since", "single", "sink", "site", "size", "sketch", "skill", "skip",
    "slack", "sleep", "slice", "slide", "slight", "slim", "slip", "slope", "slot", "slow",
    "small", "smart", "smooth", "snap", "snapshot", "snippet", "socket", "soft", "software",
    "solid", "solo", "solve", "some", "someone", "something", "sometimes", "sorry", "sort",
    "sound", "source", "space", "span", "spare", "spawn", "speak", "spec", "special", "specific",
    "specify", "speed", "spend", "spent", "spill", "spin", "split", "spot", "spread", "spring",
    "sql", "sqlite", "square", "stable", "stack", "stage", "stale", "stand", "standard", "star",
    "start", "stash", "state", "static", "station", "stats", "status", "stay", "steady", "step",
    "stick", "still", "stock", "stop", "storage", "store", "story", "str", "straight", "strand",
    "strategy", "stream", "strength", "stress", "stretch", "strict", "strike", "string", "strip",
    "stroke", "strong", "struct", "structure", "stub", "stuck", "studio", "study", "stuff",
    "style", "subject", "submit", "subscribe", "subset", "subtle", "succeed", "success", "such",
    "sudden", "suffix", "suggest", "suit", "suite", "sum", "summary", "super", "supply",
    "support", "suppose", "sure", "surface", "surge", "suspend", "swap", "sweep", "sweet",
    "swift", "switch", "symbol", "sync", "syntax", "system", "tab", "table", "tablet", "tag",
    "tail", "take", "talk", "target", "tariff", "task", "tauri", "team", "tech", "technical",
    "telegram", "tell", "temp", "template", "temporary", "ten", "tenant", "tend", "tense",
    "terminal", "text", "texture", "than", "thank", "that", "the", "their", "them", "theme",
    "then", "theory", "there", "therefore", "these", "they", "thick", "thin", "thing", "think",
    "third", "though", "thought", "thread", "three", "threshold", "through", "throw", "tick",
    "ticket", "tidy", "tie", "tier", "tight", "tile", "till", "tilt", "time", "timeout", "timer",
    "timestamp", "tiny", "tip", "title", "to", "today", "together", "toggle", "token", "told",
    "toml", "tone", "tool", "top", "topic", "total", "touch", "tough", "toward", "trace",
    "track", "trade", "trader", "traffic", "trail", "train", "trait", "transfer", "transform",
    "transit", "translate", "transmit", "transport", "trap", "tray", "treat", "trend", "trial",
    "trick", "trigger", "trim", "trip", "trivial", "trouble", "true", "truly", "truncate",
    "trunk", "truth", "try", "ts", "tsx", "tuple", "tune", "tunnel", "twice", "twin", "twist",
    "two", "type", "typeof", "typescript", "typical", "ui", "ultimate", "unable", "under",
    "understand", "undo", "unfair", "unfold", "unicode", "uniform", "uninstall", "union",
    "unique", "unit", "unite", "unity", "unknown", "unless", "unlike", "unlikely", "unload",
    "unlock", "unpack", "unsafe", "until", "unusual", "unwrap", "up", "update", "upgrade",
    "upload", "upon", "upper", "upstream", "url", "usage", "usb", "usd", "use", "used", "useful",
    "user", "usual", "usually", "utf", "util", "utility", "utilize", "vacuum", "vague", "val",
    "valid", "validate", "value", "vec", "vector", "vendor", "verbose", "verify", "version",
    "versus", "vertical", "very", "via", "viable", "video", "view", "viewer", "virtual",
    "visible", "vision", "visit", "visual", "vital", "void", "volatile", "volume", "vote",
    "vscode", "wait", "wake", "walk", "wall", "wallet", "want", "war", "warm", "warn", "warning",
    "was", "watch", "water", "wave", "way", "we", "weak", "web", "webhook", "webview", "week",
    "weight", "weird", "welcome", "well", "went", "were", "west", "what", "whatever", "when",
    "whenever", "where", "whereas", "whether", "which", "while", "white", "who", "whole", "whom",
    "whose", "why", "wide", "width", "will", "win", "window", "windows", "wire", "wish", "with",
    "withdraw", "within", "without", "word", "work", "worker", "workflow", "world", "worry",
    "worse", "worst", "worth", "would", "wrap", "wrapper", "write", "writer", "wrong", "wrote",
    "xml", "yaml", "year", "yes", "yet", "yield", "you", "young", "your", "yourself", "youtube",
    "zero", "zip", "zone", "zoom",
];

/// Gán prior có chủ đích cho nhóm collision đã kiểm duyệt (Spec 1.2 + phản biện P0).
/// Mọi từ collision khác sinh từ corpus nhưng không có trong bảng này nhận prior mặc định `0`
/// (hòa chọn tiếng Việt trong chế độ V).
fn curated_prior(raw: &str) -> Option<i16> {
    let p = match raw {
        // Spec 1.2 / 1.3 bắt buộc
        "cos" => -3,
        "as" => -2,
        "this" | "low" | "mix" | "max" => 0,
        "rust" | "list" | "host" | "docs" | "now" => 1,
        "test" | "us" | "cast" => 2,
        "is" | "cost" => 3,

        // Nhóm ưu tiên tiếng Anh cũ (từ ngắn / âm tiết Việt vô nghĩa)
        "if" | "of" | "or" | "her" | "hex" | "per" | "how" | "soon" | "row" => 3,

        // Nhóm dev mạnh & nhóm nuốt 2 phím dấu thanh (Codex P0 chốt +3)
        "var" | "ref" | "xor" | "peer" | "lex" | "dir" => 3,
        "terms" | "virus" | "major" | "horse" | "burst" | "thirst" => 3,
        "bias" | "busy" | "hero" | "norm" | "boost" | "roast" | "thorn" | "those" | "thus"
        | "turn" | "term" | "burn" | "born" | "down" | "poor" | "door" | "horn" | "lawn"
        | "taxi" => 2,

        // Nhóm bảo vệ tiếng Việt mạnh (âm hoặc 0: chỉ sang EN khi có cụm/ngữ cảnh rõ)
        "queen" | "teen" | "car" => -2,
        "its" | "char" | "own" | "too" | "see" | "seen" | "tee" | "moon" | "noon" | "visa"
        | "toast" | "lost" | "bar" | "his" | "sir" | "air" | "nor" | "lens" | "cow" | "mow"
        | "sow" | "tow" | "vow" | "hair" | "chair" | "harm" | "arm" | "pair" | "par" | "lose"
        | "roof" => -1,

        "post" | "trust" | "quest" | "tree" | "last" | "rest" | "best" | "most" | "nest"
        | "must" | "past" | "vast" | "bus" | "gas" | "dust" | "chest" | "box" | "tax"
        | "room" | "seem" | "sex" | "six" => 0,
        _ => return None,
    };
    Some(p)
}

/// Bảng bigram khởi tạo (prev1, raw_collision, weight) — Spec 1.3 + các ca đối nghịch P0.
const BIGRAMS: &[(&str, &str, i16)] = &[
    // Spec 1.3
    ("cast", "as", 8),
    ("dùng", "as", 8),
    ("châu", "as", -8),
    ("đông", "as", -8),
    ("hàm", "cos", 8),
    ("dùng", "rust", 8),
    ("học", "rust", 8),
    ("bánh", "test", -8),
    ("chạy", "test", 8),
    ("dây", "cost", -8),
    ("bé", "us", -8),
    ("mập", "us", -8),
    ("nước", "mix", -8),
    ("cái", "this", 8),
    ("check", "this", 8),
    ("kỳ", "this", -8),
    ("kì", "this", -8),
    ("làm", "low", -8),
    ("higher", "low", 8),
    ("chim", "host", -8),
    ("đọc", "docs", 8),
    ("nói", "docs", -8),
    ("thắt", "now", -8),
    // Bổ sung chất lượng cao từ vòng đối chiếu P0
    ("save", "as", 8),
    ("same", "as", 8),
    ("such", "as", 8),
    ("known", "as", 8),
    ("import", "as", 8),
    ("viết", "test", 8),
    ("total", "cost", 8),
    ("low", "cost", 8),
    ("code", "rust", 8),
    ("viết", "rust", 8),
    ("bằng", "rust", 8),
    ("tạo", "list", 8),
    ("xem", "docs", 8),
    ("đi", "mix", -8),
    ("bố", "this", -8),
    ("phớt", "low", -8),
    ("tiếng", "host", -8),
    ("xạo", "docs", -8),
    ("đeo", "now", -8),
    ("cột", "now", -8),
    ("không", "queen", -8),
    ("xin", "visa", 8),
    ("trộm", "visa", -8),
    ("binary", "tree", 8),
    ("git", "tree", 8),
    ("dom", "tree", 8),
    ("my", "own", 8),
    ("cảm", "own", -8),
    ("main", "quest", 8),
    ("side", "quest", 8),
    ("chữ", "as", -8),
    ("vãi", "of", -8),
];

/// Bảng trigram khởi tạo (prev2, prev1, raw_collision, weight) — Spec 1.3.
/// Dùng `"@num"` để đại diện cho `CTX_NUM`.
const TRIGRAMS: &[(&str, &str, &str, i16)] = &[
    ("cái", "bug", "as", -10),
    ("mua", "@num", "list", -10),
    ("tạo", "@num", "list", 10),
    ("mua", "một", "list", -10),
    ("tạo", "một", "list", 10),
    ("đơn", "vị", "list", -10),
    ("định", "nghĩa", "char", 10),
];

/// Bảng gợi ý prefix (prefix, prev1_or_none, hint) — Spec 2.1.
const PREFIX_HINTS: &[(&str, Option<&str>, u8)] = &[
    ("us", None, HINT_PREFER_RAW),
    ("use", None, HINT_PREFER_RAW),
    ("user", None, HINT_PREFER_RAW),
    ("is", None, HINT_PREFER_RAW),
    ("as", Some("function"), HINT_CONTEXT_DEFER),
    ("as", Some("await"), HINT_CONTEXT_DEFER),
    ("asy", Some("function"), HINT_CONTEXT_DEFER),
    ("asy", Some("await"), HINT_CONTEXT_DEFER),
];

fn is_dual_collision(raw: &str) -> bool {
    let mut w = Word::new();
    for c in raw.chars() {
        w.push(c);
    }
    w.has_dual_candidates()
}

/// Sinh blob nhị phân Layout v1 và trả về `(blob, stats_summary)`.
pub(crate) fn build_lexicon_blob() -> (Vec<u8>, String) {
    // 1. Thu thập collision thật từ tất cả nguồn qua chính `Word::has_dual_candidates()`.
    let mut candidates: BTreeSet<&str> = BTreeSet::new();
    for &w in EN_ANCHORS {
        candidates.insert(w);
    }
    for &(_, raw, _) in BIGRAMS {
        candidates.insert(raw);
    }
    for &(_, _, raw, _) in TRIGRAMS {
        candidates.insert(raw);
    }
    // Các từ collision từ P0 audit & Spec 1.2/1.3 (kể cả từ không có trong EN_ANCHORS như cos).
    for w in [
        "air", "arm", "as", "bar", "best", "bias", "boost", "born", "box", "burn", "burst", "bus",
        "busy", "car", "cast", "chair", "char", "chest", "cos", "cost", "cow", "dir", "docs",
        "door", "down", "dust", "gas", "hair", "harm", "her", "hero", "hex", "his", "horn",
        "horse", "host", "how", "if", "is", "its", "last", "lawn", "lens", "lex", "list", "lose",
        "lost", "low", "major", "max", "mix", "moon", "most", "mow", "must", "nest", "noon", "nor",
        "norm", "now", "of", "or", "own", "pair", "par", "past", "peer", "per", "poor", "post",
        "queen", "quest", "ref", "rest", "roar", "roast", "roof", "room", "row", "rust", "see",
        "seem", "seen", "sex", "sir", "six", "soar", "soon", "sow", "tax", "taxi", "tee", "teen",
        "term", "terms", "test", "thirst", "this", "thorn", "those", "thus", "toast", "too",
        "torn", "tow", "town", "tree", "trust", "turn", "us", "var", "vary", "vast", "virus",
        "visa", "vow", "xor",
    ] {
        candidates.insert(w);
    }

    let mut k_map: BTreeMap<u64, (&str, i16)> = BTreeMap::new();
    let mut skipped_pack = 0usize;
    let mut non_dual_ignored = 0usize;
    for raw in candidates {
        if !is_dual_collision(raw) {
            non_dual_ignored += 1;
            continue;
        }
        let Some(packed) = pack_ascii(raw) else {
            skipped_pack += 1;
            continue;
        };
        let prior = curated_prior(raw).unwrap_or(0);
        k_map.insert(packed, (raw, prior));
    }

    // 2. Xây bảng từ vựng V (chữ thường NFC, sắp theo UTF-8 bytes) và flags.
    let mut v_map: BTreeMap<String, u8> = BTreeMap::new();
    let mut set_vocab = |word: &str, class_flag: u8| {
        if word == "@num" {
            return;
        }
        let key = word.to_lowercase();
        let entry = v_map.entry(key).or_insert(class_flag);
        // Ưu tiên StrongVi / StrongEn hơn Neutral nếu cùng xuất hiện; Ambiguous giữ nguyên nếu là collision.
        if (*entry & 0x03) == FLAG_NEUTRAL {
            *entry = (*entry & !0x03) | (class_flag & 0x03);
        }
    };

    for &w in VI_ANCHORS {
        set_vocab(w, FLAG_VI);
    }
    for &w in EN_ANCHORS {
        // Từ nằm trong K là Ambiguous (không được tăng en_streak trực tiếp!).
        let is_coll = pack_ascii(w).is_some_and(|p| k_map.contains_key(&p));
        set_vocab(w, if is_coll { FLAG_AMBIGUOUS } else { FLAG_EN });
    }
    for &(w, _, _) in BIGRAMS {
        set_vocab(w, FLAG_NEUTRAL);
    }
    for &(w2, w1, _, _) in TRIGRAMS {
        set_vocab(w2, FLAG_NEUTRAL);
        set_vocab(w1, FLAG_NEUTRAL);
    }
    for &(_, p1, _) in PREFIX_HINTS {
        if let Some(w) = p1 {
            set_vocab(w, FLAG_EN);
        }
    }
    // Đánh dấu cờ GenericLeft.
    for &w in GENERIC_LEFT {
        let e = v_map.entry(w.to_lowercase()).or_insert(FLAG_VI);
        *e |= FLAG_GENERIC_LEFT;
    }

    // Tạo bảng ánh xạ word -> vocab_id và raw -> collision_id.
    let v_list: Vec<(String, u8)> = v_map.into_iter().collect();
    let v_ids: BTreeMap<&str, u16> = v_list
        .iter()
        .enumerate()
        .map(|(i, (w, _))| (w.as_str(), CTX_VOCAB_START + i as u16))
        .collect();
    let resolve_ctx = |w: &str| -> u16 {
        if w == "@num" {
            CTX_NUM
        } else {
            *v_ids
                .get(w)
                .unwrap_or_else(|| panic!("thiếu từ ngữ cảnh trong V: {w:?}"))
        }
    };

    let k_list: Vec<(u64, &str, i16)> = k_map
        .into_iter()
        .map(|(p, (raw, prior))| (p, raw, prior))
        .collect();
    let k_ids: BTreeMap<&str, u16> = k_list
        .iter()
        .enumerate()
        .map(|(i, (_, raw, _))| (*raw, (i + 1) as u16))
        .collect();
    let resolve_coll = |raw: &str| -> u16 {
        *k_ids
            .get(raw)
            .unwrap_or_else(|| panic!("thiếu collision trong K: {raw:?}"))
    };

    // 3. Xây bảng H, B, T (kiểm tra trùng khóa có 2 trọng số khác nhau!).
    let mut h_map: BTreeMap<(u64, u16), u8> = BTreeMap::new();
    for &(pfx, prev1, hint) in PREFIX_HINTS {
        let packed = pack_ascii(pfx).expect("prefix hợp lệ");
        let p1_id = prev1.map_or(CTX_NONE, resolve_ctx);
        if let Some(old) = h_map.insert((packed, p1_id), hint) {
            assert_eq!(old, hint, "trùng khóa H với hai hint khác nhau: {pfx:?}");
        }
    }

    let mut b_map: BTreeMap<(u16, u16), i16> = BTreeMap::new();
    for &(prev1, raw, weight) in BIGRAMS {
        let key = (resolve_ctx(prev1), resolve_coll(raw));
        if let Some(old) = b_map.insert(key, weight) {
            assert_eq!(
                old, weight,
                "trùng khóa B với hai trọng số khác nhau: ({prev1}, {raw})"
            );
        }
    }

    let mut t_map: BTreeMap<(u16, u16, u16), i16> = BTreeMap::new();
    for &(prev2, prev1, raw, weight) in TRIGRAMS {
        let key = (resolve_ctx(prev2), resolve_ctx(prev1), resolve_coll(raw));
        if let Some(old) = t_map.insert(key, weight) {
            assert_eq!(
                old, weight,
                "trùng khóa T với hai trọng số khác nhau: ({prev2}, {prev1}, {raw})"
            );
        }
    }

    // 4. Đóng gói nhị phân Layout v1.
    let mut pool = Vec::new();
    let mut v_sec = Vec::with_capacity(v_list.len() * 3);
    for (word, flags) in &v_list {
        let off = u16::try_from(pool.len()).expect("pool vượt 65535 byte");
        v_sec.extend_from_slice(&off.to_le_bytes());
        v_sec.push(*flags);
        pool.extend_from_slice(word.as_bytes());
    }
    let pool_len = u16::try_from(pool.len()).expect("pool_len vượt u16");

    let mut k_sec = Vec::with_capacity(k_list.len() * 10);
    for &(packed, _, prior) in &k_list {
        k_sec.extend_from_slice(&packed.to_le_bytes());
        k_sec.extend_from_slice(&prior.to_le_bytes());
    }

    let mut h_sec = Vec::with_capacity(h_map.len() * 11);
    for (&(packed, p1), &hint) in &h_map {
        h_sec.extend_from_slice(&packed.to_le_bytes());
        h_sec.extend_from_slice(&p1.to_le_bytes());
        h_sec.push(hint);
    }

    let mut b_sec = Vec::with_capacity(b_map.len() * 6);
    for (&(p1, cid), &w) in &b_map {
        b_sec.extend_from_slice(&p1.to_le_bytes());
        b_sec.extend_from_slice(&cid.to_le_bytes());
        b_sec.extend_from_slice(&w.to_le_bytes());
    }

    let mut t_sec = Vec::with_capacity(t_map.len() * 8);
    for (&(p2, p1, cid), &w) in &t_map {
        t_sec.extend_from_slice(&p2.to_le_bytes());
        t_sec.extend_from_slice(&p1.to_le_bytes());
        t_sec.extend_from_slice(&cid.to_le_bytes());
        t_sec.extend_from_slice(&w.to_le_bytes());
    }

    let total_bytes = (HEADER_LEN as usize
        + v_sec.len()
        + k_sec.len()
        + h_sec.len()
        + b_sec.len()
        + t_sec.len()
        + pool.len()) as u32;

    let mut blob = Vec::with_capacity(total_bytes as usize);
    blob.extend_from_slice(&MAGIC);
    blob.extend_from_slice(&VERSION.to_le_bytes());
    blob.extend_from_slice(&HEADER_LEN.to_le_bytes());
    blob.extend_from_slice(&total_bytes.to_le_bytes());
    blob.extend_from_slice(&RULES_REV.to_le_bytes());
    blob.extend_from_slice(&(v_list.len() as u16).to_le_bytes());
    blob.extend_from_slice(&(k_list.len() as u16).to_le_bytes());
    blob.extend_from_slice(&(h_map.len() as u16).to_le_bytes());
    blob.extend_from_slice(&(b_map.len() as u16).to_le_bytes());
    blob.extend_from_slice(&(t_map.len() as u16).to_le_bytes());
    blob.extend_from_slice(&pool_len.to_le_bytes());
    blob.extend_from_slice(&0u32.to_le_bytes());

    blob.extend_from_slice(&v_sec);
    blob.extend_from_slice(&k_sec);
    blob.extend_from_slice(&h_sec);
    blob.extend_from_slice(&b_sec);
    blob.extend_from_slice(&t_sec);
    blob.extend_from_slice(&pool);

    // Xác minh ngược lại bằng chính reader runtime!
    let parsed = Lexicon::from_bytes(&blob).expect("blob vừa sinh phải parse được");
    parsed
        .validate_deep()
        .expect("blob vừa sinh phải qua validate_deep");

    let summary = format!(
        "V={} K={} H={} B={} T={} pool={}B total={}B (skipped_pack={}, non_dual={})",
        v_list.len(),
        k_list.len(),
        h_map.len(),
        b_map.len(),
        t_map.len(),
        pool.len(),
        blob.len(),
        skipped_pack,
        non_dual_ignored
    );
    (blob, summary)
}

#[test]
#[ignore]
fn generate_static_lexicon() {
    let (blob, summary) = build_lexicon_blob();
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/lexicon_v1.bin");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    std::fs::write(&out, &blob).unwrap();
    println!("Wrote {} ({summary})", out.display());
}

#[test]
fn static_lexicon_khop_generator() {
    let (expected, _summary) = build_lexicon_blob();
    assert_eq!(
        crate::lexicon::STATIC_BLOB,
        expected.as_slice(),
        "data/lexicon_v1.bin bị lệch với generator; chạy `cargo test -p cua-core generate_static_lexicon -- --ignored`"
    );
}
