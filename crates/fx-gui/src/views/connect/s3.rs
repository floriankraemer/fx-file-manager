//! The S3 form: a provider preset decides which address fields appear.

use super::widgets::{TextField, check_row, hint, row, secret_hint, text_row};
use eframe::egui::{ComboBox, Ui};
use fx_app::{FormDraft, S3Preset, s3_fields, t};

const PRESETS: [S3Preset; 5] = [
    S3Preset::Aws,
    S3Preset::R2,
    S3Preset::B2,
    S3Preset::MinIO,
    S3Preset::Other,
];

fn preset_label(preset: S3Preset) -> &'static str {
    match preset {
        S3Preset::Aws => t("connect.s3.aws"),
        S3Preset::R2 => t("connect.s3.r2"),
        S3Preset::B2 => t("connect.s3.b2"),
        S3Preset::MinIO => t("connect.s3.minio"),
        S3Preset::Other => t("connect.s3.custom"),
    }
}

fn region_hint(preset: S3Preset) -> Option<&'static str> {
    match preset {
        S3Preset::Aws => Some(t("connect.s3.region_hint_aws")),
        S3Preset::B2 => Some(t("connect.s3.region_hint_b2")),
        S3Preset::MinIO => Some(t("connect.s3.region_hint_minio")),
        S3Preset::R2 | S3Preset::Other => None,
    }
}

fn endpoint_hint(preset: S3Preset) -> &'static str {
    match preset {
        S3Preset::MinIO => t("connect.s3.endpoint_hint_minio"),
        _ => t("connect.s3.endpoint_hint_other"),
    }
}

pub fn fields(ui: &mut Ui, draft: &mut FormDraft) {
    provider(ui, draft);
    ui.add_space(4.0);
    address(ui, draft);
    ui.add_space(4.0);
    credentials(ui, draft);
    let prefix = TextField::new(t("connect.s3.prefix")).placeholder("photos/2026/");
    text_row(ui, &prefix, &mut draft.prefix);
    hint(ui, t("connect.s3.prefix_hint"));
}

fn provider(ui: &mut Ui, draft: &mut FormDraft) {
    row(ui, t("connect.s3.provider"), |ui| {
        ComboBox::from_id_salt("connect-s3-provider")
            .selected_text(preset_label(draft.s3_preset))
            .show_ui(ui, |ui| {
                for preset in PRESETS {
                    ui.selectable_value(&mut draft.s3_preset, preset, preset_label(preset));
                }
            })
            .response
    });
}

fn address(ui: &mut Ui, draft: &mut FormDraft) {
    let shown = s3_fields(draft.s3_preset);
    let preset = draft.s3_preset;
    text_row(
        ui,
        &TextField::new(t("connect.s3.bucket")),
        &mut draft.bucket,
    );
    if shown.account_id {
        text_row(
            ui,
            &TextField::new(t("connect.s3.account_id")),
            &mut draft.account_id,
        );
        hint(ui, t("connect.s3.account_id_hint"));
    }
    if shown.endpoint {
        let endpoint =
            TextField::new(t("connect.s3.endpoint")).placeholder("https://minio.local:9000");
        text_row(ui, &endpoint, &mut draft.endpoint);
        hint(ui, endpoint_hint(preset));
    }
    if shown.region {
        text_row(
            ui,
            &TextField::new(t("connect.s3.region")),
            &mut draft.region,
        );
        region_hint(preset)
            .into_iter()
            .for_each(|text| hint(ui, text));
    }
}

fn credentials(ui: &mut Ui, draft: &mut FormDraft) {
    let editing = draft.editing.is_some();
    text_row(
        ui,
        &TextField::new(t("connect.s3.access_key")),
        &mut draft.access_key_id,
    );
    let secret = TextField::new(t("connect.s3.secret_key")).password();
    text_row(ui, &secret, &mut draft.secret_access_key);
    secret_hint(ui, editing);
    check_row(ui, t("connect.s3.temporary"), &mut draft.temporary);
    if draft.temporary {
        let token = TextField::new(t("connect.s3.session_token")).password();
        text_row(ui, &token, &mut draft.session_token);
    }
}
