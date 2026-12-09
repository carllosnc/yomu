use gpui::actions;

actions!(
    yomu_app,
    [
        ToggleLanguage,
        QuitApp,
        NextPage,
        PrevPage,
        BackToLibrary,
        ToggleDirection,
        ToggleLayout,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        ToggleFullscreen,
        CopySelection,
        ScrollUp,
        ScrollDown,
        ActivateSelected,
        NextFolder,
        PrevFolder,
    ]
);
