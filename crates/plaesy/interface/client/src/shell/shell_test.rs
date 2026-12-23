use super::*;

#[test]
fn ids_with_reserved_characters_round_trip() {
    for id in ["a/b", "x y", "100%", "ü-ß", "q?r#s", "%2F"] {
        let flow = Page::FlowEditor(id.to_owned());
        assert_eq!(route(&path_for(&flow)), flow, "flow {id}");
        let data = Page::DataEditor(id.to_owned());
        assert_eq!(route(&path_for(&data)), data, "data {id}");
        let doc = Page::Document {
            kind: "flow-ir/1".to_owned(),
            id: id.to_owned(),
        };
        assert_eq!(route(&path_for(&doc)), doc, "document {id}");
    }
}

#[test]
fn encoded_slash_in_an_id_stays_one_segment() {
    assert_eq!(route("/flows/a%2Fb"), Page::FlowEditor("a/b".to_owned()));
    assert_eq!(
        path_for(&Page::FlowEditor("a/b".to_owned())),
        "/flows/a%2Fb"
    );
}

#[test]
fn decode_keeps_malformed_escapes_as_they_are() {
    assert_eq!(decode_part("100%"), "100%");
    assert_eq!(decode_part("%zz"), "%zz");
    assert_eq!(decode_part("a%2fb"), "a/b");
}

#[test]
fn path_for_round_trips_through_route() {
    let pages = [
        Page::FlowList,
        Page::FlowEditor("flw_1".to_owned()),
        Page::DataList,
        Page::DataEditor("dat_1".to_owned()),
        Page::Document {
            kind: "flow-ir/1".to_owned(),
            id: "x".to_owned(),
        },
    ];
    for page in pages {
        assert_eq!(route(&path_for(&page)), page);
    }
    assert_eq!(path_for(&Page::FlowList), "/flows");
}

#[test]
fn breadcrumb_names_the_section_then_the_item() {
    assert_eq!(breadcrumb(&Page::FlowList), vec!["Flow".to_owned()]);
    assert_eq!(
        breadcrumb(&Page::FlowEditor("f1".to_owned())),
        vec!["Flow".to_owned(), "f1".to_owned()]
    );
    assert_eq!(
        breadcrumb(&Page::DataEditor("crm".to_owned())),
        vec!["Data".to_owned(), "crm".to_owned()]
    );
    assert_eq!(
        breadcrumb(&Page::NotFound),
        vec!["Tidak ditemukan".to_owned()]
    );
}

#[test]
fn shell_routes_known_paths() {
    assert_eq!(route("/flows"), Page::FlowList);
    assert_eq!(route("/flows/f1"), Page::FlowEditor("f1".to_owned()));
    assert_eq!(route("/data/crm"), Page::DataEditor("crm".to_owned()));
    assert_eq!(route("/"), Page::FlowList);
}

#[test]
fn shell_decodes_slash_in_document_kind() {
    assert_eq!(
        route("/documents/flow-ir%2F1/checkout"),
        Page::Document {
            kind: "flow-ir/1".to_owned(),
            id: "checkout".to_owned()
        }
    );
}

#[test]
fn shell_routes_tasks_page_and_guards_it() {
    assert_eq!(route("/tasks"), Page::TaskList);
    assert_eq!(path_for(&Page::TaskList), "/tasks");
    assert_eq!(breadcrumb(&Page::TaskList), vec!["Task".to_owned()]);
    assert!(!Guard::new(&["flow:read"]).allows(&Page::TaskList));
    assert!(Guard::new(&["tasks:read"]).allows(&Page::TaskList));
    assert_eq!(
        nav(&Guard::new(&["flow:read", "tasks:read"])),
        vec![Page::FlowList, Page::Project, Page::TaskList]
    );
}

#[test]
fn shell_routes_chat_page_and_guards_it() {
    assert_eq!(route("/chat"), Page::Chat);
    assert_eq!(path_for(&Page::Chat), "/chat");
    assert_eq!(breadcrumb(&Page::Chat), vec!["Chat".to_owned()]);
    assert!(!Guard::new(&["flow:read"]).allows(&Page::Chat));
    assert!(Guard::new(&["chat:read"]).allows(&Page::Chat));
    assert_eq!(
        nav(&Guard::new(&["flow:read", "chat:read", "tasks:read"])),
        vec![Page::FlowList, Page::Chat, Page::Project, Page::TaskList]
    );
}

#[test]
fn shell_routes_settings_page_and_guards_it() {
    assert_eq!(route("/settings"), Page::Settings);
    assert_eq!(path_for(&Page::Settings), "/settings");
    assert_eq!(breadcrumb(&Page::Settings), vec!["Settings".to_owned()]);
    assert!(!Guard::new(&["chat:read"]).allows(&Page::Settings));
    assert!(Guard::new(&["settings:read"]).allows(&Page::Settings));
}

#[test]
fn shell_unknown_path_is_not_found() {
    assert_eq!(route("/tidak/ada/sama/sekali"), Page::NotFound);
    assert_eq!(route("/documents/x"), Page::NotFound);
}

#[test]
fn shell_guard_blocks_pages_without_permission() {
    let guard = Guard::new(&["flow:read"]);
    assert!(guard.allows(&Page::FlowList));
    assert!(!guard.allows(&Page::DataList));
    assert!(guard.allows(&Page::NotFound), "404 tidak memerlukan izin");
}

#[test]
fn shell_nav_lists_only_allowed_pages() {
    assert_eq!(
        nav(&Guard::new(&["flow:read", "data:read"])),
        vec![Page::FlowList]
    );
    assert!(nav(&Guard::new(&["data:read"])).is_empty());
    assert!(nav(&Guard::default()).is_empty());
}

#[test]
fn gap_ux_ui_006_halaman_awal_mengikuti_url() {
    assert_eq!(start_page("/data"), Page::DataList);
    assert_eq!(
        start_page("/flows/flw_1"),
        Page::FlowEditor("flw_1".to_owned())
    );
    assert_eq!(start_page("/"), Page::FlowList);
    let halaman = Page::Document {
        kind: "flow-ir/1".to_owned(),
        id: "x".to_owned(),
    };
    assert_eq!(start_page(&path_for(&halaman)), halaman);
}

#[test]
fn gap_ux_ui_002_tab_data_tidak_tampil_tanpa_halaman() {
    let semua_izin = Guard::new(&["flow:read", "data:read", "documents:read"]);
    let tab: Vec<Page> = nav(&semua_izin);
    assert!(
        !tab.contains(&Page::DataList),
        "tab Data harus disembunyikan selama halamannya belum ada: {tab:?}"
    );
    assert_eq!(tab, vec![Page::FlowList]);
}

#[test]
fn shell_routes_project_page_and_guards_it() {
    assert_eq!(route("/projects"), Page::Project);
    assert_eq!(path_for(&Page::Project), "/projects");
    assert_eq!(route("/proyek"), Page::NotFound);
    assert_eq!(breadcrumb(&Page::Project), vec!["Proyek".to_owned()]);
    assert!(!Guard::new(&[]).allows(&Page::Project));
    assert!(Guard::new(&["tasks:read"]).allows(&Page::Project));
}
