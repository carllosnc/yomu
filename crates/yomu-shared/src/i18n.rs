use yomu_core::Language;

/// Localized UI strings for a given [`Language`].
#[derive(Debug, Clone, Copy)]
pub struct Strings {
    /// Window and header title.
    pub app_title: &'static str,
    /// Subtitle shown under the header title.
    pub subtitle: &'static str,
    /// Section title for the sample counter card.
    pub counter_label: &'static str,
    /// Label for the increment action button.
    pub increment: &'static str,
    /// Label for the decrement action button.
    pub decrement: &'static str,
    /// Label for the reset action button.
    pub reset: &'static str,
    /// Prefix label for the language switcher button.
    pub language_label: &'static str,
    /// Footer hint listing available keyboard shortcuts.
    pub shortcuts_hint: &'static str,
}

impl Strings {
    /// Returns the static string table for the requested language.
    pub fn for_language(lang: Language) -> Self {
        match lang {
            Language::En => Self {
                app_title: "Yomu",
                subtitle: "Native GPU-accelerated books, comics & manga reader",
                counter_label: "Interactive State Counter",
                increment: "Increment",
                decrement: "Decrement",
                reset: "Reset",
                language_label: "Language",
                shortcuts_hint: "Shortcuts: + / - to update, R to reset, L to switch language",
            },
            Language::Pt => Self {
                app_title: "Yomu",
                subtitle: "Leitor nativo acelerado por GPU para livros, comics e mangás",
                counter_label: "Contador de Estado Interativo",
                increment: "Incrementar",
                decrement: "Decrementar",
                reset: "Zerar",
                language_label: "Idioma",
                shortcuts_hint: "Atalhos: + / - para alterar, R para zerar, L para trocar idioma",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_exist_for_all_languages() {
        let en = Strings::for_language(Language::En);
        let pt = Strings::for_language(Language::Pt);

        assert!(!en.subtitle.is_empty());
        assert!(!pt.subtitle.is_empty());
        assert_ne!(en.increment, pt.increment);
    }
}
