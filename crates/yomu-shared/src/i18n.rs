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
    /// Copy selected text label.
    pub copy_text: &'static str,
    /// Generate quote image button label.
    pub generate_quote_image: &'static str,
    /// Quote card title header.
    pub quote_card_title: &'static str,
    /// Light quote style label.
    pub quote_style_light: &'static str,
    /// Dark quote style label.
    pub quote_style_dark: &'static str,
    /// Sepia quote style label.
    pub quote_style_sepia: &'static str,
    /// Save PNG export button label.
    pub save_png: &'static str,
    /// Copy image to clipboard button label.
    pub copy_image: &'static str,
    /// Close dialog/overlay button label.
    pub close_label: &'static str,
    /// Page reference label in quote card.
    pub page_label: &'static str,
    /// Chapter reference label in quote card.
    pub chapter_label: &'static str,
    /// Short uppercase language code for toggle buttons (`"EN"` / `"PT"`).
    pub lang_code: &'static str,
    /// Section reference label in text reader header.
    pub section_label: &'static str,
    /// Toast message when quote is saved.
    pub quote_saved: &'static str,
    /// Toast message when quote image is copied.
    pub quote_copied: &'static str,
    /// Section label above folders in library sidebar.
    pub folders_label: &'static str,
    /// Context menu label to reload a library folder.
    pub reload_folder: &'static str,
    /// Context menu label to remove a library folder.
    pub remove_folder: &'static str,
    /// Status message shown while scanning library folders.
    pub scanning_library: &'static str,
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
                copy_text: "Copy",
                generate_quote_image: "Quote Image",
                quote_card_title: "Create Quote",
                quote_style_light: "Light",
                quote_style_dark: "Dark",
                quote_style_sepia: "Sepia",
                save_png: "Save PNG",
                copy_image: "Copy Image",
                close_label: "Close",
                page_label: "Page",
                chapter_label: "Chapter",
                lang_code: "EN",
                section_label: "Section",
                quote_saved: "Quote saved successfully",
                quote_copied: "Image copied to clipboard",
                folders_label: "FOLDERS",
                reload_folder: "Reload Folder",
                remove_folder: "Remove Folder",
                scanning_library: "Scanning folders...",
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
                copy_text: "Copiar",
                generate_quote_image: "Cartão de Citação",
                quote_card_title: "Criar Citação",
                quote_style_light: "Claro",
                quote_style_dark: "Escuro",
                quote_style_sepia: "Sépia",
                save_png: "Salvar PNG",
                copy_image: "Copiar Imagem",
                close_label: "Fechar",
                page_label: "Página",
                chapter_label: "Capítulo",
                lang_code: "PT",
                section_label: "Seção",
                quote_saved: "Citação salva com sucesso",
                quote_copied: "Imagem copiada para a área de transferência",
                folders_label: "PASTAS",
                reload_folder: "Recarregar Pasta",
                remove_folder: "Remover Pasta",
                scanning_library: "Escaneando pastas...",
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

        assert!(!en.copy_text.is_empty());
        assert!(!pt.copy_text.is_empty());
        assert!(!en.generate_quote_image.is_empty());
        assert!(!pt.generate_quote_image.is_empty());
        assert!(!en.quote_card_title.is_empty());
        assert!(!pt.quote_card_title.is_empty());
        assert!(!en.quote_style_light.is_empty());
        assert!(!pt.quote_style_light.is_empty());
        assert!(!en.quote_style_dark.is_empty());
        assert!(!pt.quote_style_dark.is_empty());
        assert!(!en.quote_style_sepia.is_empty());
        assert!(!pt.quote_style_sepia.is_empty());
        assert!(!en.save_png.is_empty());
        assert!(!pt.save_png.is_empty());
        assert!(!en.copy_image.is_empty());
        assert!(!pt.copy_image.is_empty());
        assert!(!en.close_label.is_empty());
        assert!(!pt.close_label.is_empty());
        assert!(!en.page_label.is_empty());
        assert!(!pt.page_label.is_empty());
        assert!(!en.chapter_label.is_empty());
        assert!(!pt.chapter_label.is_empty());
        assert!(!en.quote_saved.is_empty());
        assert!(!pt.quote_saved.is_empty());
        assert!(!en.quote_copied.is_empty());
        assert!(!pt.quote_copied.is_empty());
        assert!(!en.folders_label.is_empty());
        assert!(!pt.folders_label.is_empty());
        assert!(!en.reload_folder.is_empty());
        assert!(!pt.reload_folder.is_empty());
        assert!(!en.remove_folder.is_empty());
        assert!(!pt.remove_folder.is_empty());
        assert!(!en.scanning_library.is_empty());
        assert!(!pt.scanning_library.is_empty());

        assert_ne!(en.generate_quote_image, pt.generate_quote_image);
    }
}
