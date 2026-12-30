// The installer and the browser must agree on every advertised extension.
pub const TYPES: &[(&str, &str, &[&str])] = &[
    (
        "LiraHTML",
        "HTML-документ Lira",
        &[".htm", ".html", ".shtml"],
    ),
    ("LiraMHTML", "Веб-архив Lira", &[".mht", ".mhtml"]),
    ("LiraPDF", "PDF-документ Lira", &[".pdf"]),
    ("LiraSVG", "Изображение SVG", &[".svg"]),
];
