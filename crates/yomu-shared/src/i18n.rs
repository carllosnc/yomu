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
    /// Library sidebar header.
    pub library_title: &'static str,
    /// Filter label for all items.
    pub all_items: &'static str,
    /// Filter label for recent items.
    pub recent_items: &'static str,
    /// Button label to add a library folder.
    pub add_folder: &'static str,
    /// Search input placeholder.
    pub search_placeholder: &'static str,
    /// Empty library heading.
    pub empty_library_title: &'static str,
    /// Empty library description.
    pub empty_library_desc: &'static str,
    /// Back to library button label.
    pub back_to_library: &'static str,
    /// Table of contents label.
    pub toc_label: &'static str,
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
                library_title: "Library",
                all_items: "All",
                recent_items: "Recent",
                add_folder: "Add Folder",
                search_placeholder: "Search titles...",
                empty_library_title: "No library folders configured",
                empty_library_desc: "Select a folder containing your books, comics, or manga. Subfolders become categories automatically.",
                back_to_library: "Library",
                toc_label: "Contents",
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
                library_title: "Biblioteca",
                all_items: "Todos",
                recent_items: "Recentes",
                add_folder: "Adicionar Pasta",
                search_placeholder: "Buscar títulos...",
                empty_library_title: "Nenhuma pasta configurada",
                empty_library_desc: "Selecione uma pasta com seus livros, comics ou mangás. As subpastas viram categorias automaticamente.",
                back_to_library: "Biblioteca",
                toc_label: "Sumário",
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
