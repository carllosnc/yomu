use gpui::actions;

actions!(
    yomu_app,
    [
        Increment,
        Decrement,
        ResetCounter,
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
    ]
);
