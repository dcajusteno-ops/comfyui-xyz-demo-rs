# Go 测试 → Rust 测试映射（S1.10）

> 2026-12-27 · 源项目 `desktop-source/**/*_test.go` 共 **21 文件 / 125 条 `Test*`**（4,012 行）。
> 本表逐条记录等价 Rust 测试（允许按 Rust 习惯拆分/合并，但覆盖点一一对应）。
> 运行：`cargo test --workspace`（`dwm_round_trip_probe` 为 `#[ignore]` 人工探针，见文末）。

## 汇总

| Go 测试文件 | 条数 | Rust 落点 |
|---|---:|---|
| `internal/api/anima_image_test.go` | 2 | `xyz-server::anima_image` 单测 + `tests/routes.rs` |
| `internal/api/api_test.go` | 7 | `xyz-server/tests/routes.rs` |
| `internal/api/imagemgr_test.go` | 14 | `xyz-server/tests/imagemgr.rs` |
| `internal/api/static_test.go` | 1 | `xyz-server/tests/skeleton.rs` |
| `internal/api/theme_test.go` | 4 | `xyz-server/tests/routes.rs` |
| `internal/api/trash_windows_test.go` | 3 | `xyz-platform::recycle` 单测 |
| `internal/api/uistate_test.go` | 5 | `xyz-server/tests/skeleton.rs` |
| `internal/api/window_test.go` | 5 | `xyz-core::window_appearance` 单测 + `tests/routes.rs` |
| `internal/launcher/launcher_test.go` | 5 | `xyz-server::launcher` 单测 + `tests/routes.rs` |
| `internal/media/exampleimages_serve_test.go` | 1 | `xyz-server::media` 单测 |
| `internal/media/media_test.go` | 4 | `xyz-core::exampleimages` / `xyz-core::lora` 单测 |
| `internal/mobile/mobile_test.go` | 5 | `xyz-core::mobile` 单测 |
| `internal/noobai/engine_test.go` | 34 | `xyz-core/tests/noobai_dataset.rs` + `noobai_engine.rs` |
| `internal/noobai/generation_test.go` | 11 | `xyz-core::noobai::workflow` 单测 + `noobai_engine.rs` + `xyz-server/tests/noobai.rs` |
| `internal/noobai/lora_test.go` | 5 | `xyz-core::noobai::{lora,lora_words}` 单测 + `noobai_engine.rs` |
| `internal/noobai/progress_test.go` | 3 | `xyz-core::noobai::progress` 单测 |
| `internal/proxy/proxy_test.go` | 3 | `xyz-comfy/tests/proxy.rs` |
| `internal/storage/storage_test.go` | 6 | `xyz-server::storage` 单测 |
| `internal/winchrome/dwm_probe_test.go` | 1 | `xyz-platform::dwm::tests::dwm_round_trip_probe`（`#[ignore]`） |
| `internal/winchrome/winchrome_test.go` | 5 | `xyz-platform::dwm` 单测 |
| `winstate_test.go` | 1 | `xyz-platform::window` 单测 |
| **合计** | **125** | |

## 逐条映射

### `internal/api/anima_image_test.go`（2）

| Go 测试 | Rust 测试 |
|---|---|
| `TestIsAllowedAnimaImageURL` | `xyz-server::anima_image::tests::allowlist_matches_go` |
| `TestHandleAnimaImageRejectsBadInput` | `xyz-server/tests/routes.rs::anima_image_rejects_bad_input` |

### `internal/api/api_test.go`（7）

| Go 测试 | Rust 测试 |
|---|---|
| `TestNotes_GetDefault_Post_GetBack_Conflict` | `xyz-server/tests/routes.rs::notes_get_default_post_get_back_conflict_and_backup` |
| `TestNotes_BackupFileCreated` | `xyz-server/tests/routes.rs::notes_get_default_post_get_back_conflict_and_backup` |
| `TestPrompts_DefaultMergeAndRevision` | `xyz-server/tests/routes.rs::prompts_default_merge_and_revision` |
| `TestWildcards_ListAndWrite` | `xyz-server/tests/routes.rs::wildcards_list_and_write_dev_layout` |
| `TestWildcards_ExeLayoutUsesRuntimeDirAndSeeds` | `xyz-server/tests/routes.rs::wildcards_exe_layout_seeds_and_serves` |
| `TestWildcards_DevLayoutKeepsSourceDir` | `xyz-server/tests/routes.rs::wildcards_dev_layout_keeps_source_dir` |
| `TestFsBrowse` | `xyz-server/tests/routes.rs::fs_browse_lists_folders` |

### `internal/api/imagemgr_test.go`（14）

| Go 测试 | Rust 测试 |
|---|---|
| `TestDetectImageOutputDir` | `xyz-server/tests/imagemgr.rs::detect_image_output_dir_cases` |
| `TestIsInsideImageRoot` | `xyz-server/tests/imagemgr.rs::is_inside_image_root_cases` |
| `TestImageConfig_FromArgvAndKeys` | `xyz-server/tests/imagemgr.rs::image_config_from_argv_and_keys` |
| `TestImageConfig_UnreachableKeepsKeys` | `xyz-server/tests/imagemgr.rs::image_config_unreachable_keeps_keys` |
| `TestImageConfig_SaveRootOnlyFromLoopback` | `xyz-server/tests/imagemgr.rs::image_config_save_root_only_from_loopback` |
| `TestImageBrowse` | `xyz-server/tests/imagemgr.rs::image_browse_lists_folders_and_images` |
| `TestImageBrowse_MissingDirReturnsNearest` | `xyz-server/tests/imagemgr.rs::image_browse_missing_dir_returns_nearest` |
| `TestImageFile_ServesOnlyInsideRoot` | `xyz-server/tests/imagemgr.rs::image_file_serves_only_inside_root` |
| `TestImageConfig_TrashToggle` | `xyz-server/tests/imagemgr.rs::image_config_trash_toggle` |
| `TestImageDelete_PermanentWhenTrashDisabled` | `xyz-server/tests/imagemgr.rs::image_delete_permanent_when_trash_disabled` |
| `TestImageDelete_ReportsPerFile` | `xyz-server/tests/imagemgr.rs::image_delete_reports_per_file` |
| `TestImageDelete_RejectsNonJSON` | `xyz-server/tests/imagemgr.rs::image_delete_validation_errors` |
| `TestImageHandleService` | `xyz-server/tests/imagemgr.rs::image_handle_service` |
| `TestImageService_ServesStandalonePage` | `xyz-server/tests/imagemgr.rs::image_service_serves_standalone_page` |

### `internal/api/static_test.go`（1）

| Go 测试 | Rust 测试 |
|---|---|
| `TestStaticHandlerCacheHeaders` | `xyz-server/tests/skeleton.rs::static_assets_cache_headers_etag_and_range` |

### `internal/api/theme_test.go`（4）

| Go 测试 | Rust 测试 |
|---|---|
| `TestThemeStoreDiskRoundTrip` | `xyz-server/tests/routes.rs::theme_disk_round_trip_and_rejects` |
| `TestThemeStoreRejects` | `xyz-server/tests/routes.rs::theme_disk_round_trip_and_rejects` |
| `TestThemeStoreEmptyListIsArray` | `xyz-server/tests/routes.rs::theme_disk_round_trip_and_rejects` |
| `TestThemeStoreMemoryMode` | `xyz-server/tests/routes.rs::theme_memory_mode_does_not_touch_disk` |

### `internal/api/trash_windows_test.go`（3）

| Go 测试 | Rust 测试 |
|---|---|
| `TestTrashStructLayout` | `xyz-platform::recycle::tests::shfileopstruct_layout` |
| `TestTrashWindows_MovesToRecycleBin` | `xyz-platform::recycle::tests::moves_to_recycle_bin` |
| `TestTrashRejectsUnsafePaths` | `xyz-platform::recycle::tests::rejects_unsafe_paths` |

### `internal/api/uistate_test.go`（5）

| Go 测试 | Rust 测试 |
|---|---|
| `TestUiState_GetDefault_Put_Merge_DeleteKey` | `xyz-server/tests/skeleton.rs::ui_state_roundtrip_merge_and_errors` |
| `TestUiState_Delete_ClearsAll` | `xyz-server/tests/skeleton.rs::ui_state_roundtrip_merge_and_errors` |
| `TestUiState_Validation` | `xyz-server/tests/skeleton.rs::ui_state_validation_cases` |
| `TestUiState_InMemoryMode` | `xyz-server/tests/skeleton.rs::ui_state_in_memory_mode_does_not_touch_disk` |
| `TestUiState_CorruptFile_FallsBackToEmpty` | `xyz-server/tests/skeleton.rs::ui_state_corrupt_file_falls_back_to_empty` |

### `internal/api/window_test.go`（5）

| Go 测试 | Rust 测试 |
|---|---|
| `TestLoadPersistedAppearance` | `xyz-core::window_appearance::tests::loads_persisted_appearance_cases` |
| `TestLoadPersistedAppearanceMissingFile` | `xyz-core::window_appearance::tests::missing_file_returns_zero_value` |
| `TestWindowHandlerDesktopFlagWithoutApplier` | `xyz-server/tests/routes.rs::window_appearance_web_mode_is_stub` |
| `TestWindowHandlerPersistSkippedInMemory` | `xyz-server/tests/routes.rs::window_appearance_in_memory_skips_persist` |
| `TestWindowHandlerPersistKeepsOtherKeys` | `xyz-server/tests/routes.rs::window_appearance_desktop_applies_and_persists` |

### `internal/launcher/launcher_test.go`（5）

| Go 测试 | Rust 测试 |
|---|---|
| `TestResolveLaunchCommand` | `xyz-server::launcher::tests::resolve_launch_command_matches_go` |
| `TestIsWebURL` | `xyz-server::launcher::tests::is_web_url_matches_go` |
| `TestSplitLaunchArgs` | `xyz-server::launcher::tests::split_launch_args_matches_go` |
| `TestLauncher_CRUD_Roundtrip` | `xyz-server/tests/routes.rs::launcher_crud_roundtrip_and_validation` |
| `TestLauncher_Run_Validation` | `xyz-server/tests/routes.rs::launcher_run_and_icon_validation` |

### `internal/media/exampleimages_serve_test.go`（1）

| Go 测试 | Rust 测试 |
|---|---|
| `TestServeExampleFileRange` | `xyz-server::media::tests::serve_example_file_range` |

### `internal/media/media_test.go`（4）

| Go 测试 | Rust 测试 |
|---|---|
| `TestIsPrivateIP` | `xyz-core::exampleimages::tests::private_ip_matches_go` |
| `TestIsAllowedMediaURL` | `xyz-core::exampleimages::tests::allowed_media_url_matches_go` |
| `TestIsAllowedSafetensorsPath` | `xyz-core::lora::tests::allowed_safetensors_path_rules` |
| `TestExtractSafetensorsMetadata` | `xyz-core::lora::tests::extract_metadata_cases` |

### `internal/mobile/mobile_test.go`（5）

| Go 测试 | Rust 测试 |
|---|---|
| `TestParseMultipart` | `xyz-core::mobile::tests::parse_multipart_matches_go` |
| `TestExtractTextsFromHistory` | `xyz-core::mobile::tests::extract_texts_matches_go` |
| `TestPickLanIP` | `xyz-core::mobile::tests::pick_lan_ip_matches_go` |
| `TestBuildWd14Workflow` | `xyz-core::mobile::tests::build_wd14_workflow_matches_go` |
| `TestGenSanitizeParams` | `xyz-core::mobile::tests::sanitize_gen_params_matches_go` |

### `internal/noobai/engine_test.go`（34）

| Go 测试 | Rust 测试 |
|---|---|
| `TestDataScale` | `xyz-core/tests/noobai_dataset.rs::data_scale` |
| `TestPinyinInitials` | `xyz-core/tests/noobai_dataset.rs::pinyin_initials_match` |
| `TestCharacterSearchAliases` | `xyz-core/tests/noobai_dataset.rs::character_search_aliases` |
| `TestTagLevelIndex` | `xyz-core/tests/noobai_dataset.rs::tag_level_index` |
| `TestLevelGating` | `xyz-core/tests/noobai_engine.rs::level_gating` |
| `TestSFWBlocksNSFW` | `xyz-core/tests/noobai_engine.rs::sfw_blocks_nsfw` |
| `TestDeterminism` | `xyz-core/tests/noobai_engine.rs::determinism` |
| `TestTagCap` | `xyz-core/tests/noobai_engine.rs::tag_cap` |
| `TestExtraBodyLevelFilter` | `xyz-core/tests/noobai_engine.rs::extra_body_level_filter` |
| `TestSelectedRole` | `xyz-core/tests/noobai_engine.rs::selected_role` |
| `TestTwoRolesForce2Girls` | `xyz-core/tests/noobai_engine.rs::two_roles_force_2girls` |
| `TestShortRoleName` | `xyz-core/tests/noobai_engine.rs::short_role_name` |
| `TestCoreInjectionAndModes` | `xyz-core/tests/noobai_engine.rs::core_injection_and_modes` |
| `TestNegativeProfiles` | `xyz-core/tests/noobai_engine.rs::negative_profiles` |
| `TestLazyposAlwaysFirst` | `xyz-core/tests/noobai_engine.rs::lazypos_always_first` |
| `TestRatingTags` | `xyz-core/tests/noobai_engine.rs::rating_tags` |
| `TestTokensAndChunks` | `xyz-core/tests/noobai_engine.rs::tokens_and_chunks` |
| `TestOutfitProbability` | `xyz-core/tests/noobai_engine.rs::outfit_probability` |
| `TestAvoidRepeat` | `xyz-core/tests/noobai_engine.rs::avoid_repeat` |
| `TestScenePick` | `xyz-core/tests/noobai_engine.rs::scene_pick` |
| `TestOutfitStyle` | `xyz-core/tests/noobai_engine.rs::outfit_style` |
| `TestQualityProfiles` | `xyz-core/tests/noobai_engine.rs::quality_profiles` |
| `TestLockOption` | `xyz-core/tests/noobai_engine.rs::lock_option` |
| `TestDisableOutfitSection` | `xyz-core/tests/noobai_engine.rs::disable_outfit_section` |
| `TestCoreYieldsToActiveOutfit` | `xyz-core/tests/noobai_engine.rs::core_yields_to_active_outfit` |
| `TestCoreYieldsToLockedField` | `xyz-core/tests/noobai_engine.rs::core_yields_to_locked_field` |
| `TestHairColorOverride` | `xyz-core/tests/noobai_engine.rs::hair_color_override` |
| `TestMaxTwoPersons` | `xyz-core/tests/noobai_engine.rs::max_two_persons` |
| `TestAssemble` | `xyz-core/tests/noobai_engine.rs::assemble` |
| `TestStatePersistence` | `xyz-core/tests/noobai_engine.rs::state_persistence` |
| `TestHealthPayload` | `xyz-core/tests/noobai_dataset.rs::health_payload` |
| `TestArtistsData` | `xyz-core/tests/noobai_dataset.rs::artists_data` |
| `TestArtistIndexAndSearch` | `xyz-core/tests/noobai_dataset.rs::artist_index_and_search` |
| `TestArtistRoll` | `xyz-core/tests/noobai_dataset.rs::artist_roll` |

### `internal/noobai/generation_test.go`（11）

| Go 测试 | Rust 测试 |
|---|---|
| `TestBuildWorkflowWithoutLora` | `xyz-core::noobai::workflow::tests::build_workflow_without_lora` |
| `TestComfyHistoryError` | `xyz-core::noobai::workflow::tests::history_error_and_images` |
| `TestBuildWorkflowLoraChain` | `xyz-core::noobai::workflow::tests::build_workflow_lora_chain` |
| `TestBuildWorkflowHires` | `xyz-core::noobai::workflow::tests::build_workflow_hires` |
| `TestPickNegative` | `xyz-core::noobai::workflow::tests::pick_negative_matches_go` |
| `TestApplyLoraTriggers` | `xyz-core::noobai::workflow::tests::apply_lora_triggers_matches_go` |
| `TestNormalizeGenerationSettings` | `xyz-core/tests/noobai_engine.rs::normalize_generation_settings_matches_go` |
| `TestLoadGenOptions` | `xyz-server/tests/noobai.rs::gen_options_and_degraded`（+ `gen_flow_with_mock_comfy`） |
| `TestLoadGenOptionsDegraded` | `xyz-server/tests/noobai.rs::gen_options_and_degraded`（+ `gen_running_interrupt_and_unavailable`） |
| `TestExtractGenImages` | `xyz-core::noobai::workflow::tests::history_error_and_images` |
| `TestGenJobPayload` | `xyz-core/tests/noobai_engine.rs::gen_job_payload` |

### `internal/noobai/lora_test.go`（5）

| Go 测试 | Rust 测试 |
|---|---|
| `TestLoraPathHelpers` | `xyz-core::noobai::lora::tests::path_helpers_match_go` |
| `TestLoraPreviewPath` | `xyz-core::noobai::lora::tests::preview_path_matches_go` |
| `TestCleanTriggerWords` | `xyz-core::noobai::lora::tests::clean_trigger_words_matches_go` |
| `TestTriggerWordsFromMetadata` | `xyz-core::noobai::lora_words::tests::trigger_words_from_metadata_matches_go` |
| `TestDisabledLoraSkipped` | `xyz-core/tests/noobai_engine.rs::disabled_lora_skipped` |

### `internal/noobai/progress_test.go`（3）

| Go 测试 | Rust 测试 |
|---|---|
| `TestProgressStateSkipsPlaceholderNodes` | `xyz-core::noobai::progress::tests::progress_state_skips_placeholder_nodes` |
| `TestProgressLegacyMessage` | `xyz-core::noobai::progress::tests::progress_legacy_message` |
| `TestProgressNeverExceedsTotal` | `xyz-core::noobai::progress::tests::progress_never_exceeds_total` |

### `internal/proxy/proxy_test.go`（3）

| Go 测试 | Rust 测试 |
|---|---|
| `TestInterruptClearsPendingThenStopsAll` | `xyz-comfy/tests/proxy.rs::interrupt_clears_pending_then_stops_all` |
| `TestLegacyQueueClearPayloadIsConverted` | `xyz-comfy/tests/proxy.rs::legacy_queue_clear_payload_is_converted` |
| `TestQueueDeleteIsForwardedAsPost` | `xyz-comfy/tests/proxy.rs::queue_delete_is_forwarded_as_post` |

### `internal/storage/storage_test.go`（6）

| Go 测试 | Rust 测试 |
|---|---|
| `TestMarshalIndentNoHTMLNoTrailingNewline` | `xyz-server::storage::tests::marshal_indent_no_html_no_trailing_newline` |
| `TestParseJSONObject` | `xyz-server::storage::tests::parse_json_object_empty_big_int_and_non_object` |
| `TestReadJSONBody_Limit` | `xyz-server::storage::tests::read_json_body_limit` |
| `TestAtomicWriteJSONWithBackup_AndPrune` | `xyz-server::storage::tests::atomic_write_json_with_backup_and_prune` |
| `TestWriteQueue_SerializesAndIsolatesFailures` | `xyz-server::storage::tests::write_queue_serializes_and_isolates_failures` |
| `TestSendError_RespectsStatus` | `xyz-server::storage::tests::send_error_respects_status` |

### `internal/winchrome/dwm_probe_test.go`（1）

| Go 测试 | Rust 测试 |
|---|---|
| `TestDwmRoundTrip` | `xyz-platform::dwm::tests::dwm_round_trip_probe`（`#[ignore]`，手动 `cargo test -p xyz-platform dwm_round_trip_probe -- --ignored --nocapture`；本机实测 caps 四项全 true、immersive dark 读回 1） |

### `internal/winchrome/winchrome_test.go`（5）

| Go 测试 | Rust 测试 |
|---|---|
| `TestParseHex` | `xyz-platform::dwm::tests::parses_hex_colors_like_go` |
| `TestColorRefIsBGR` | `xyz-platform::dwm::tests::parses_hex_colors_like_go` |
| `TestSpecialColorConstants` | `xyz-platform::dwm::tests::special_color_constants` |
| `TestApplierWithoutWindowIsNoop` | `xyz-platform::dwm::tests::applier_without_window_is_noop` |
| `TestAttachAndDetachDetection` | `xyz-platform::dwm::tests::attach_and_detach_detection` |

### `winstate_test.go`（1）

| Go 测试 | Rust 测试 |
|---|---|
| `TestLoadWindowSize` | `xyz-platform::window::tests::load_window_size_restores_clamps_and_falls_back` |

## 说明

- Rust 侧另有大量超出 Go 测试范围的契约/集成测试（`xyz-server/tests/{routes,imagemgr,media,mobile,noobai,proxy_routes,skeleton}.rs`、`xyz-comfy/tests/proxy.rs`、`xyz-core/tests/noobai_*.rs`），覆盖 Go 测试未涉及的边界（413、405、Range/304/416、SSE、慢生成/中断、路径清理 307 等）。
- Go 的 `TestDwmRoundTrip` 默认 `t.Skip`（需 `WINCHROME_PROBE=1`）；Rust 对应 `#[ignore]`，默认不跑。
- 对拍脚本（`.scratch/noobai-parity.mjs` 等）与 Playwright E2E（S1.11）不计入 125 条映射。
