//! Protocol of Dlanor: disk volumes, directory treemap, dev artifact cleaner,
//! and the collector basket.

#[bern::protocol(namespace = "dlanor", version = 1)]
pub mod dlanor {
    use bern::prelude::*;

    /// Development ecosystem category for build artifact scanning.
    #[value]
    pub enum ArtifactKind {
        #[label(tr! { "zh-Hans" => "全部", "en" => "All" })]
        All,
        #[label(tr! { "zh-Hans" => "Rust", "en" => "Rust" })]
        Rust,
        #[label(tr! { "zh-Hans" => "Node", "en" => "Node" })]
        Node,
        #[label(tr! { "zh-Hans" => "Gradle", "en" => "Gradle" })]
        Gradle,
        #[label(tr! { "zh-Hans" => "Xcode", "en" => "Xcode" })]
        Xcode,
        #[label(tr! { "zh-Hans" => "Python", "en" => "Python" })]
        Python,
        #[label(tr! { "zh-Hans" => "其他", "en" => "Other" })]
        Other,
    }

    /// Filter artifacts by how long ago their project was last modified.
    #[value]
    pub enum CleanAgeFilter {
        #[label(tr! { "zh-Hans" => "全部时间", "en" => "Any Age" })]
        All,
        #[label(tr! { "zh-Hans" => "7 天以上未改", "en" => "> 7 Days" })]
        Days7,
        #[label(tr! { "zh-Hans" => "30 天以上未改", "en" => "> 30 Days" })]
        Days30,
        #[label(tr! { "zh-Hans" => "90 天以上未改", "en" => "> 90 Days" })]
        Days90,
    }

    /// Visual tone for a treemap tile and matching directory row.
    #[value]
    pub enum TileTone {
        #[label(tr! { "zh-Hans" => "岩灰", "en" => "Slate" })]
        Slate,
        #[label(tr! { "zh-Hans" => "钢蓝", "en" => "Steel" })]
        Steel,
        #[label(tr! { "zh-Hans" => "青瓷", "en" => "Teal" })]
        Teal,
        #[label(tr! { "zh-Hans" => "鼠尾草", "en" => "Sage" })]
        Sage,
        #[label(tr! { "zh-Hans" => "琥珀", "en" => "Amber" })]
        Amber,
        #[label(tr! { "zh-Hans" => "梅紫", "en" => "Plum" })]
        Plum,
        #[label(tr! { "zh-Hans" => "Rust target", "en" => "Rust target" })]
        RustAlert,
        #[label(tr! { "zh-Hans" => "构建产物", "en" => "Build Artifact" })]
        DevWarn,
        #[label(tr! { "zh-Hans" => "其余", "en" => "Other" })]
        Muted,
    }

    /// A mounted storage volume or root entry point.
    #[value]
    pub struct Volume {
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub path: String,
        pub total_bytes: i64,
        pub used_bytes: i64,
        pub free_bytes: i64,
        pub used_ratio: f64,
        #[content]
        pub summary: String,
    }

    /// One breadcrumb segment in the active directory path.
    #[value]
    pub struct Crumb {
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub path: String,
        pub is_current: bool,
    }

    /// A positioned rectangle in the current-level squarified treemap.
    #[value]
    pub struct TreemapTile {
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub path: String,
        #[content]
        pub size_label: String,
        #[content]
        pub share_label: String,
        pub size_bytes: i64,
        pub share: f64,
        pub x: f64,
        pub y: f64,
        pub w: f64,
        pub h: f64,
        pub is_dir: bool,
        pub is_aggregate: bool,
        pub is_rust_target: bool,
        pub in_collector: bool,
        pub tone: TileTone,
        pub show_label: bool,
        pub show_size: bool,
    }

    /// A directory or file row in the sibling list beside the treemap.
    #[value]
    pub struct DirEntry {
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub path: String,
        #[content]
        pub size_label: String,
        #[content]
        pub share_label: String,
        #[content]
        pub tag: String,
        pub size_bytes: i64,
        pub share: f64,
        pub is_dir: bool,
        pub is_rust_target: bool,
        pub in_collector: bool,
        pub tone: TileTone,
    }

    /// A detected development build artifact (e.g. Cargo `target/`, `node_modules/`).
    #[value]
    pub struct DevArtifact {
        pub id: String,
        #[content]
        pub project_name: String,
        #[content]
        pub project_path: String,
        #[content]
        pub artifact_path: String,
        #[content]
        pub kind_label: String,
        #[content]
        pub size_label: String,
        #[content]
        pub age_label: String,
        pub kind: ArtifactKind,
        pub size_bytes: i64,
        pub days_stale: i64,
        pub is_workspace: bool,
        pub selected: bool,
        pub in_collector: bool,
    }

    /// An entry staged in the DaisyDisk-style collector basket before deletion.
    #[value]
    pub struct CollectorItem {
        pub id: String,
        #[content]
        pub name: String,
        #[content]
        pub path: String,
        #[content]
        pub size_label: String,
        pub size_bytes: i64,
        pub is_rust_target: bool,
    }

    #[state]
    pub struct State {
        pub volumes: Vec<Volume>,
        pub needs_all_files_permission: bool,

        pub has_scan: bool,
        pub show_volumes: bool,
        pub scanning: bool,
        pub scanned_files: i64,
        #[content]
        pub scan_root_name: String,
        #[content]
        pub scan_root_path: String,
        #[content]
        pub current_name: String,
        #[content]
        pub current_path: String,
        #[content]
        pub current_size_label: String,
        pub current_size_bytes: i64,
        pub breadcrumbs: Vec<Crumb>,
        pub tiles: Vec<TreemapTile>,
        pub compact_tiles: Vec<TreemapTile>,
        #[content]
        pub orbital_json: String,
        #[content]
        pub stage_items_json: String,
        #[content]
        pub landing_json: String,
        #[content]
        pub last_staged_path: String,
        #[content]
        pub last_landing_path: String,
        pub dev_focus_seq: i64,
        pub entries: Vec<DirEntry>,
        pub entry_count: i64,
        pub can_go_up: bool,
        pub reclaimable_count: i64,
        pub reclaimable_bytes: i64,
        #[content]
        pub reclaimable_size_label: String,

        pub dev_scanning: bool,
        pub dev_scanned: bool,
        #[content]
        pub dev_root_path: String,
        pub dev_filter_kind: ArtifactKind,
        pub dev_filter_age: CleanAgeFilter,
        pub dev_artifacts: Vec<DevArtifact>,
        pub dev_total_bytes: i64,
        #[content]
        pub dev_total_label: String,
        pub dev_count: i64,
        pub dev_rust_count: i64,
        #[content]
        pub dev_rust_size_label: String,
        pub dev_selected_count: i64,
        #[content]
        pub dev_selected_size_label: String,

        pub collector: Vec<CollectorItem>,
        pub collector_count: i64,
        pub collector_bytes: i64,
        pub collector_ratio: f64,
        #[content]
        pub collector_size_label: String,
        pub cleaning: bool,
        pub confirm_clean_open: bool,
        pub confirm_dev_clean_open: bool,
        #[content]
        pub last_notice: String,
        pub notice_seq: i64,
        #[content]
        pub error_message: String,
    }

    #[commands]
    pub trait Commands {
        #[idempotent]
        fn refresh_volumes(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn toggle_volumes(&mut self) -> Result<(), CommandError>;

        fn request_all_files_permission(&mut self) -> Result<(), CommandError>;

        #[errors("invalid_path", "scan_failed")]
        fn scan_path(&mut self, path: String) -> Result<(), CommandError>;

        #[errors("invalid_path", "scan_failed")]
        fn scan_folder(&mut self, folder: MediaSource) -> Result<(), CommandError>;

        #[idempotent]
        fn cancel_scan(&mut self) -> Result<(), CommandError>;

        #[errors("invalid_path")]
        fn navigate_to(&mut self, path: String) -> Result<(), CommandError>;

        #[idempotent]
        fn navigate_up(&mut self) -> Result<(), CommandError>;

        #[errors("unavailable")]
        fn open_in_file_manager(&mut self, path: String) -> Result<(), CommandError>;

        #[errors("unavailable")]
        fn copy_path(&mut self, path: String) -> Result<(), CommandError>;

        fn collector_toggle(&mut self, path: String) -> Result<(), CommandError>;

        fn collector_remove(&mut self, id: String) -> Result<(), CommandError>;

        #[idempotent]
        fn collector_clear(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn request_clean_collector(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn cancel_clean_collector(&mut self) -> Result<(), CommandError>;

        #[errors("delete_refused", "delete_failed")]
        fn confirm_clean_collector(&mut self) -> Result<(), CommandError>;

        #[errors("invalid_path", "scan_failed")]
        fn scan_dev_path(&mut self, path: String) -> Result<(), CommandError>;

        #[errors("invalid_path", "scan_failed")]
        fn scan_dev_folder(&mut self, folder: MediaSource) -> Result<(), CommandError>;

        #[errors("invalid_path", "scan_failed")]
        fn quick_open_dev_clean(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn set_dev_filter_kind(&mut self, kind: ArtifactKind) -> Result<(), CommandError>;

        #[idempotent]
        fn set_dev_filter_age(&mut self, age: CleanAgeFilter) -> Result<(), CommandError>;

        fn toggle_dev_artifact(&mut self, id: String) -> Result<(), CommandError>;

        #[idempotent]
        fn select_all_dev_artifacts(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn clear_dev_selection(&mut self) -> Result<(), CommandError>;

        fn add_selected_dev_to_collector(&mut self) -> Result<(), CommandError>;

        fn stage_all_reclaimable(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn request_clean_dev_selected(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn cancel_clean_dev_selected(&mut self) -> Result<(), CommandError>;

        #[errors("delete_refused", "delete_failed")]
        fn confirm_clean_dev_selected(&mut self) -> Result<(), CommandError>;

        #[idempotent]
        fn dismiss_error(&mut self) -> Result<(), CommandError>;
    }
}
