use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

static CURRENT_LANG: OnceLock<Lang> = OnceLock::new();

/// Detecta el idioma del sistema desde `LC_ALL`, `LC_MESSAGES` o `LANG`.
/// Si empieza con `es`, usa Español; en cualquier otro caso usa Inglés por defecto.
pub fn current_lang() -> Lang {
    *CURRENT_LANG.get_or_init(|| {
        let locale = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LC_MESSAGES"))
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default()
            .to_lowercase();

        if locale.starts_with("es") {
            Lang::Es
        } else {
            Lang::En
        }
    })
}

/// Devuelve el texto en español o inglés según el idioma detectado del sistema.
pub fn tr<'a>(es: &'a str, en: &'a str) -> &'a str {
    match current_lang() {
        Lang::Es => es,
        Lang::En => en,
    }
}
