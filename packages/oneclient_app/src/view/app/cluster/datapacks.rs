use std::collections::HashMap;
use std::path::PathBuf;

use freya::prelude::*;
use freya::router::RouterContext;
use oneclient_content::packages::ContentType;
use oneclient_core::{DataPackInfo, PackIcon};

use crate::components::{Button, CardLayout, ContextMenu, Dropdown, Icon, IconType};
use crate::hooks::{
    add_world_datapacks, bundle_overrides_map, bundles_with_status_items, cluster_content_items,
    delete_world_datapack, query_is_loading, spawn_world_task, stale_hashes, try_cluster_worlds,
    try_world_datapacks, use_bundle_overrides, use_bundles_with_status, use_cluster,
    use_cluster_content, use_cluster_worlds, use_datapack_world, use_dispatch, use_folder_packs,
    use_package_updates, use_view_state, use_world_datapacks,
};
use crate::i18n::{t, tf};
use crate::layout::cluster_content;
use crate::theme::colors;
use crate::{Actions, Route};

use super::cluster_not_found;
use super::folder_list::{
    CardIcon, FolderCard, PACKAGE_ROWS, confirm_dialog, content_box, folder_button, layout_toggle,
    matches_search, notify_in_use, search_input, toolbar_action, toolbar_panel,
    use_game_folder_in_use,
};
use super::package_manager::{
    PackageManager, bundle_categories, bundle_packages, copy_list_button, empty_hint,
    empty_shell, empty_title, folder_pack_rows, use_content_meta,
};
use super::textures::PacksFolderWatch;

const WORLD_PICKER_W: f32 = 240.;
const GLOBAL_SCOPE_KEY: &str = "";

#[derive(PartialEq)]
pub struct ClusterDataPacks {
    pub cluster_id: i64,
}

fn pick_and_add(cluster_id: i64, world: String, dispatch: Actions) {
    spawn(async move {
        let Some(handles) = rfd::AsyncFileDialog::new()
            .set_title(t("oneclient.cluster.datapacks.picker.title"))
            .add_filter(t("oneclient.cluster.datapacks.picker.filter"), &["zip"])
            .pick_files()
            .await
        else {
            return;
        };
        let files = handles.iter().map(|h| h.path().to_path_buf()).collect();
        spawn_world_task(
            dispatch,
            t("oneclient.cluster.datapacks.add_failed"),
            add_world_datapacks(cluster_id, world, files),
        );
    });
}

fn browse(cluster_id: i64, world: String, mut remembered: State<HashMap<i64, String>>) {
    remembered.write().insert(cluster_id, world);
    let _ = RouterContext::get().push(Route::Browser {
        cluster_id,
        package_type: "datapack".to_string(),
        pick_cluster: false,
    });
}

impl Component for ClusterDataPacks {
    fn render(&self) -> impl IntoElement {
        let cluster_id = self.cluster_id;
        let cluster = use_cluster(cluster_id);

        let worlds_query = use_cluster_worlds(cluster_id);
        let worlds = try_cluster_worlds(&worlds_query).unwrap_or_default();
        let world_names: Vec<String> = worlds.iter().map(|w| w.folder_name.clone()).collect();

        let mut remembered = use_datapack_world();
        let selected_world = remembered
            .read()
            .get(&cluster_id)
            .filter(|name| !name.is_empty() && world_names.contains(name))
            .cloned();

        let content = use_cluster_content(cluster_id, ContentType::DataPack);
        let bundles = use_bundles_with_status(cluster_id);
        let overrides = use_bundle_overrides(cluster_id);
        let updates = use_package_updates(cluster_id);
        let folder_packs = use_folder_packs(cluster_id, ContentType::DataPack);
        let bundle_items = bundles_with_status_items(&bundles);
        let content_items = cluster_content_items(&content);
        let meta = use_content_meta(&content_items, &bundle_items, ContentType::DataPack);

        let packs_query =
            use_world_datapacks(cluster_id, selected_world.clone().unwrap_or_default());
        let dispatch = use_dispatch();
        let in_use = use_game_folder_in_use(cluster.as_ref());
        let search = use_state(String::new);
        let layout = use_view_state("cluster.datapacks").layout;
        let mut menu = use_state(|| None::<(f32, f32, DataPackInfo)>);
        let mut pending_delete = use_state(|| None::<String>);

        let Some(cluster) = cluster else {
            return cluster_not_found();
        };
        let card_layout = CardLayout::from(*layout.read());

        let global_label = t("oneclient.cluster.datapacks.scope.global").to_string();
        let mut scope_labels = Vec::with_capacity(world_names.len() + 1);
        scope_labels.push(global_label.clone());
        scope_labels.extend(world_names.iter().cloned());

        let picker_names = world_names.clone();
        let current_label = selected_world.clone().unwrap_or(global_label);
        let scope_picker = (!world_names.is_empty()).then(|| {
            Dropdown::new(current_label, scope_labels)
                .width(Size::px(WORLD_PICKER_W))
                .height(Size::px(34.))
                .leading(
                    Icon::new(IconType::Globe01)
                        .size(14.)
                        .color(colors::fg_secondary()),
                )
                .on_select(move |idx: usize| {
                    if idx == 0 {
                        remembered
                            .write()
                            .insert(cluster_id, GLOBAL_SCOPE_KEY.to_string());
                    } else if let Some(name) = picker_names.get(idx - 1) {
                        remembered.write().insert(cluster_id, name.clone());
                    }
                })
                .into_element()
        });

        let Some(world) = selected_world else {
            let all_categories = bundle_categories(&bundle_items);
            let mut items = bundle_packages(
                content_items,
                &bundle_items,
                &bundle_overrides_map(&overrides),
                &meta,
                &stale_hashes(&updates),
                ContentType::DataPack,
            );
            items.extend(folder_pack_rows(folder_packs));

            let mut root = cluster_content()
                .child(PacksFolderWatch::new(&cluster, ContentType::DataPack));
            if let Some(picker) = scope_picker {
                root = root.child(toolbar_panel(Some(picker), Vec::new()));
            }
            return root
                .child(
                    PackageManager::new(
                        t("oneclient.cluster.datapacks.title"),
                        t("oneclient.cluster.package_manager.noun.data_pack.other"),
                        "datapack",
                        ContentType::DataPack,
                        cluster_id,
                        items,
                        all_categories,
                    )
                    .into_element(),
                )
                .into_element();
        };

        let folder: Option<PathBuf> = cluster
            .game_dir()
            .ok()
            .map(|d| d.join("saves").join(&world).join("datapacks"));

        let all = try_world_datapacks(&packs_query).unwrap_or_default();
        let needle = search.read().trim().to_lowercase();
        let packs: Vec<DataPackInfo> = all
            .iter()
            .filter(|p| {
                matches_search(
                    &needle,
                    &[&p.file_name, p.description.as_deref().unwrap_or_default()],
                )
            })
            .cloned()
            .collect();

        let row = {
            let packs = packs.clone();
            move |i: usize| {
                let info = packs[i].clone();
                let menu_info = info.clone();
                FolderCard {
                    icon: match info.icon.clone() {
                        Some(PackIcon::File(path)) => CardIcon::Image(path),
                        Some(PackIcon::Cached(url)) => CardIcon::Cached(url, IconType::Database01),
                        None => CardIcon::Symbol(IconType::Database01),
                    },
                    title: info.file_name.clone(),
                    badge: if info.is_dir {
                        (
                            IconType::Folder,
                            t("oneclient.cluster.datapacks.badge.folder").to_string(),
                        )
                    } else {
                        (
                            IconType::File02,
                            t("oneclient.cluster.datapacks.badge.zip").to_string(),
                        )
                    },
                    description: info.description.clone(),
                    size: info.size_bytes,
                    layout: card_layout,
                    on_context: (move |(x, y)| menu.set(Some((x, y, menu_info.clone())))).into(),
                }
                .into_element()
            }
        };

        let empty = if query_is_loading(&packs_query) {
            None
        } else if all.is_empty() {
            let add_world = world.clone();
            let add_dispatch = dispatch.clone();
            Some(
                empty_shell(IconType::FilePlus02)
                    .child(empty_title(t("oneclient.cluster.datapacks.empty.title")))
                    .child(empty_hint(t("oneclient.cluster.datapacks.empty.hint")))
                    .child(rect().height(Size::px(6.)))
                    .child(
                        rect()
                            .horizontal()
                            .spacing(8.)
                            .child({
                                let browse_world = add_world.clone();
                                Button::new()
                                    .primary()
                                    .on_press(move |_| {
                                        browse(cluster_id, browse_world.clone(), remembered)
                                    })
                                    .child(Icon::new(IconType::SearchMd).size(14.))
                                    .text(t("oneclient.common.browse"))
                            })
                            .child(
                                Button::new()
                                    .secondary()
                                    .on_press(move |_| {
                                        pick_and_add(
                                            cluster_id,
                                            add_world.clone(),
                                            add_dispatch.clone(),
                                        )
                                    })
                                    .child(Icon::new(IconType::Plus).size(14.))
                                    .text(t("oneclient.cluster.datapacks.add")),
                            ),
                    )
                    .into_element(),
            )
        } else {
            Some(
                empty_shell(IconType::SearchMd)
                    .child(empty_title(t(
                        "oneclient.cluster.datapacks.search_empty.title",
                    )))
                    .into_element(),
            )
        };

        let add_world = world.clone();
        let add_dispatch = dispatch.clone();
        let mut controls = vec![search_input(search)];
        controls.extend(folder.clone().map(folder_button));
        controls.push(layout_toggle(layout));
        if !all.is_empty() {
            let mut names: Vec<String> = all.iter().map(|p| p.file_name.clone()).collect();
            names.sort_by_key(|name| name.to_lowercase());
            controls.push(copy_list_button(
                dispatch.clone(),
                names.len(),
                t("oneclient.cluster.datapacks.noun.one"),
                t("oneclient.cluster.datapacks.noun.other"),
                move || {
                    names
                        .iter()
                        .map(|name| format!("- {name}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                },
            ));
        }
        let browse_world = world.clone();
        controls.push(
            toolbar_action(IconType::SearchMd, t("oneclient.common.browse"))
                .on_press(move |_| browse(cluster_id, browse_world.clone(), remembered))
                .into_element(),
        );
        controls.push(
            toolbar_action(IconType::Plus, t("oneclient.cluster.datapacks.add"))
                .on_press(move |_| {
                    pick_and_add(cluster_id, add_world.clone(), add_dispatch.clone())
                })
                .into_element(),
        );

        let menu_overlay = menu.read().clone().map(|(x, y, info)| {
            let delete_name = info.file_name.clone();
            let reveal = folder.clone();
            ContextMenu::new(x, y)
                .title(info.file_name.clone())
                .action(
                    IconType::Folder,
                    t("oneclient.cluster.datapacks.menu.open_folder"),
                    move |()| {
                        if let Some(dir) = &reveal {
                            crate::platform::open_path(&dir.to_string_lossy());
                        }
                    },
                )
                .separator()
                .danger_action(IconType::Trash01, t("oneclient.common.delete"), {
                    let dispatch = dispatch.clone();
                    move |()| {
                        if in_use {
                            notify_in_use(&dispatch, t("oneclient.cluster.datapacks.in_use"));
                        } else {
                            pending_delete.set(Some(delete_name.clone()));
                        }
                    }
                })
                .on_close(move |_| menu.set(None))
                .into_element()
        });

        let confirm_overlay = pending_delete.read().clone().map(|file_name| {
            let delete_world = world.clone();
            confirm_dialog(
                tf("oneclient.cluster.datapacks.delete.title", &[&file_name]),
                tf("oneclient.cluster.datapacks.delete.body", &[&world]),
                move || pending_delete.set(None),
                {
                    let dispatch = dispatch.clone();
                    move || {
                        pending_delete.set(None);
                        if in_use {
                            notify_in_use(&dispatch, t("oneclient.cluster.datapacks.in_use"));
                            return;
                        }
                        spawn_world_task(
                            dispatch.clone(),
                            t("oneclient.cluster.datapacks.delete_failed"),
                            delete_world_datapack(
                                cluster_id,
                                delete_world.clone(),
                                file_name.clone(),
                            ),
                        );
                    }
                },
            )
        });

        cluster_content()
            .child(toolbar_panel(scope_picker, controls))
            .child(content_box(
                packs.len(),
                card_layout,
                PACKAGE_ROWS,
                row,
                empty,
                Vec::new(),
            ))
            .maybe_child(menu_overlay)
            .maybe_child(confirm_overlay)
            .into_element()
    }
}
