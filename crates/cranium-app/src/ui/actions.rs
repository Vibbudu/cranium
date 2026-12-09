use cranium_core::{
    AddressBarPlacement, OverlayKind, SearchEngineId, SidebarSide, SplitOrientation, StartupMode,
    TabLayoutMode, TabSection, ThemeMode, VibrancyMaterial,
};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum UiAction {
    CloseWindow,
    MinimizeWindow,
    MaximizeToggleWindow,
    ToggleFullscreenWindow,
    StartWindowDrag,

    ToggleSidebar,
    SetSidebarWidth(f32),

    CreateTab {
        url: String,
        section: TabSection,
        activate: bool,
        in_split: bool,
    },
    CreateTabInFolder {
        folder_id: String,
    },
    ActivateTab(String),
    CloseTab(String),
    DeleteTabPermanently(String),
    ReopenClosedTab,
    DuplicateTab(String),
    SetTabSection {
        tab_id: String,
        section: TabSection,
    },
    MoveTabToFolder {
        tab_id: String,
        folder_id: Option<String>,
    },
    MoveTabToSpace {
        tab_id: String,
        space_id: String,
    },
    MoveTabDrop {
        tab_id: String,
        section: TabSection,
        folder_id: Option<String>,
        before_tab_id: Option<String>,
    },
    ResetPinnedTab(String),
    ToggleMuteTab(String),
    HibernateTab(String),
    ReorderTab {
        src_id: String,
        dst_id: String,
    },
    ClearTodayTabs,

    Navigate {
        input: String,
        tab_id: Option<String>,
    },
    GoBack,
    GoForward,
    Reload {
        hard: bool,
    },
    StopLoad,
    GoBackPane(String),
    GoForwardPane(String),
    ReloadPane {
        tab_id: String,
        hard: bool,
    },
    CopyCurrentUrl,
    CopyTabUrl(String),
    ToggleBookmark,
    RemoveBookmark(String),
    ClearHistoryRange(i64),

    ToggleSplitView,
    SplitWithTab(String),
    SplitPair {
        left_tab_id: String,
        right_tab_id: String,
    },
    CloseSplitPane(String),
    SwapSplitPanes,
    ExitSplitView,
    SetSplitRatio(f32),
    SetSplitOrientation(SplitOrientation),

    CreateFolder(String),
    ToggleFolder(String),
    RenameFolder {
        folder_id: String,
        title: String,
    },
    SetFolderColor {
        folder_id: String,
        color: [u8; 3],
    },
    DeleteFolder(String),

    SwitchSpace(String),
    ToggleSpacePinnedCollapsed(String),
    RenameSpace {
        space_id: String,
        name: String,
    },
    ReorderSpace {
        src_id: String,
        dst_id: String,
    },
    CreateSpace {
        name: String,
        theme_id: String,
        icon: String,
        profile_id: String,
    },
    UpdateSpace {
        space_id: String,
        name: String,
        theme_id: String,
        icon: String,
        profile_id: String,
    },
    DeleteSpace(String),

    ToggleReaderMode,
    TogglePictureInPicture,
    ToggleDevTools,
    PrintPage,
    TogglePrivateMode,
    SetZoomDelta(f64),
    ResetZoom,
    RespondJsDialog {
        id: u64,
        success: bool,
        input: String,
    },
    RespondPermission {
        id: u64,
        allow: bool,
        is_media: bool,
        permissions_mask: u32,
        origin: String,
        remember: bool,
    },
    RevokeSitePermission {
        origin: String,
        permission: String,
    },

    FindQuery {
        query: String,
        forward: bool,
        find_next: bool,
    },
    StopFind,

    ControlDownload {
        cef_id: u32,
        action: String,
    },
    ShowInExplorer(String),
    ClearCompletedDownloads,

    SetOverlay(OverlayKind),
    OpenInternalTab {
        url: String,
        title: String,
    },
    UpdateTheme(ThemeMode),
    UpdateVibrancy(VibrancyMaterial),
    UpdateTabLayout(TabLayoutMode),
    UpdateAddressBarPlacement(AddressBarPlacement),
    UpdateTranslucentSidebar(bool),
    UpdateSharedFavorites(bool),
    UpdateRoundedWebFrame(bool),
    UpdateSidebarSide(SidebarSide),
    UpdateHibernation(u32),
    UpdateHomeUrl(String),
    UpdateSearchEngine(SearchEngineId),
    UpdateAdBlock(bool),
    UpdateSearchSuggestions(bool),
    UpdateDoNotTrack(bool),
    UpdateGlobalPrivacyControl(bool),
    UpdateMruTabCycling(bool),
    UpdateOpenNewTabNext(bool),
    UpdateAskDownloadLocation(bool),
    UpdateStartupMode(StartupMode),
    ResetAllSettings,
    OpenDownloadFolder,
    OpenDefaultAppsSettings,

    CreateProfile {
        name: String,
        color: [u8; 3],
    },
    UpdateProfileColor {
        id: String,
        color: [u8; 3],
    },
    DeleteProfile(String),
}
