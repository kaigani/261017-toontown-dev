//! Ruling F-73 item 4 (M6 C6.1c item 3; 01 §9.1): the macOS menu delegate, without a person. The test builds a main
//! menu of real `NSMenu` and `NSMenuItem` objects, lets the host install its description delegate on the submenus, then
//! drives the delegate's `menu:willHighlightItem:` and `menuDidClose:` through the Objective-C runtime (the delegate
//! read back from the menu, as AppKit calls it) and asserts the description the host reports: the registry's label of
//! an enabled item, a disabled item's label with its reason, nothing for a separator, a submenu, an item its menu does
//! not list, or a closed menu. The menu bar's own delegate is left as it was (the menu library reads it back).
//!
//! Harness-less (`harness = false` in Cargo.toml): it runs on the process's main thread, as AppKit's menus require. On
//! other systems it does nothing (the Windows path has its own row, D-39's "View › a highlighted item's description").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSMenu, NSMenuDelegate, NSMenuItem};
    use objc2_foundation::NSString;
    use serde_json::json;
    use tt_desktop::menu_hint;

    let mtm = MainThreadMarker::new().expect("a harness-less test runs on the main thread");
    // The menu model the descriptions are read from (as the host records it after each refresh).
    menu_hint::set_model(vec![json!({ "role": "menu", "id": "view", "label": "View", "children": [
        { "role": "menuitem", "label": "Status Bar", "enabled": true, "commandId": "ui.statusBar.set" },
        { "role": "separator", "id": "s1" },
        { "role": "menu", "label": "Staging Display", "children": [
            { "role": "menuitem", "label": "Effects in Views", "enabled": false, "reason": "arrives with M7 C7.2",
              "commandId": "fx.allEffects.set" },
        ] },
    ] })]);

    let item = |title: &str| -> Retained<NSMenuItem> {
        let it = NSMenuItem::new(mtm);
        it.setTitle(&NSString::from_str(title));
        it
    };
    let menu = |title: &str| NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(title));
    // The native menus as AppKit holds them: the bar, View, and View's Staging Display.
    let bar = NSMenu::new(mtm);
    let view = menu("View");
    let status = item("Status Bar");
    view.addItem(&status);
    view.addItem(&NSMenuItem::separatorItem(mtm));
    let staging_item = item("Staging Display");
    let staging = menu("Staging Display");
    let effects = item("Effects in Views");
    effects.setEnabled(false);
    staging.addItem(&effects);
    staging_item.setSubmenu(Some(&staging));
    view.addItem(&staging_item);
    let view_item = item("View");
    view_item.setSubmenu(Some(&view));
    bar.addItem(&view_item);
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));

    // The menu library sets its own delegate on the menu bar and reads it back: the install leaves it as it is (F-78
    // item 3). A second object of the host's class stands in for it (the install would set its own, another object).
    let library = menu_hint::macos::another_delegate(mtm);
    bar.setDelegate(Some(&library));
    menu_hint::macos::install_delegates();
    let kept = bar.delegate().expect("the menu bar keeps a delegate");
    assert!(
        std::ptr::eq(Retained::as_ptr(&kept), Retained::as_ptr(&library)),
        "the menu bar's delegate is the same object after the install"
    );
    let on_view = view.delegate().expect("View has the description delegate");
    let on_staging = staging.delegate().expect("Staging Display has the description delegate");

    let mut checks = 0;
    let mut check = |what: &str, got: Option<Option<String>>, want: Option<&str>| {
        assert_eq!(got, Some(want.map(str::to_owned)), "{what}");
        println!("ok   {what}: {want:?}");
        checks += 1;
    };
    on_view.menu_willHighlightItem(&view, Some(&status));
    check("an enabled item: its registry label", menu_hint::reported_description(), Some("Status Bar"));
    on_staging.menu_willHighlightItem(&staging, Some(&effects));
    check(
        "a disabled item: its registry label and its reason",
        menu_hint::reported_description(),
        Some("Enable or disable effect display in interactive views \u{2014} arrives with M7 C7.2"),
    );
    on_view.menu_willHighlightItem(&view, view.itemAtIndex(1).as_deref());
    check("a separator: none", menu_hint::reported_description(), None);
    on_staging.menu_willHighlightItem(&staging, Some(&effects));
    on_view.menu_willHighlightItem(&view, Some(&staging_item));
    check("a submenu's own item: none", menu_hint::reported_description(), None);
    on_view.menu_willHighlightItem(&view, Some(&status));
    on_view.menu_willHighlightItem(&view, Some(&item("Not in this menu")));
    check("an item its menu does not list: none", menu_hint::reported_description(), None);
    on_view.menu_willHighlightItem(&view, Some(&status));
    on_view.menu_willHighlightItem(&view, None);
    check("the highlight moved off every item: none", menu_hint::reported_description(), None);
    on_view.menu_willHighlightItem(&view, Some(&status));
    on_view.menuDidClose(&view);
    check("the menu closed: none", menu_hint::reported_description(), None);
    println!("{checks} checks passed");
}
