use msla_core::{
    config,
    model_parser::load_model,
    types::{
        model::{Model, ir::PrintingIR},
        peripheral::StepperPositioning,
    },
};
use std::{sync::Arc, time::Duration};
use tempfile::tempdir;
use tokio::sync::OnceCell;

const LAYER_TABLE: usize = 0x84;
const LAYER_RECORD_SIZE: usize = 36;
const LAYER_DATA: usize = LAYER_TABLE + 3 * LAYER_RECORD_SIZE;
const PREVIEW_HEADER: usize = LAYER_DATA + 9;
const PREVIEW_DATA: usize = PREVIEW_HEADER + 16;

fn write_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_f32(data: &mut [u8], offset: usize, value: f32) {
    write_u32(data, offset, value.to_bits());
}

fn photon_file() -> Vec<u8> {
    let mut data = vec![0; PREVIEW_DATA];
    write_u32(&mut data, 0x00, 0x12fd0019);
    write_u32(&mut data, 0x04, 2);
    write_f32(&mut data, 0x20, 0.125);
    write_u32(&mut data, 0x30, 1);
    write_u32(&mut data, 0x34, 4);
    write_u32(&mut data, 0x38, 2);
    write_u32(&mut data, 0x3c, PREVIEW_HEADER as u32);
    write_u32(&mut data, 0x40, LAYER_TABLE as u32);
    write_u32(&mut data, 0x44, 3);
    write_f32(&mut data, 0x70, 5.0);
    write_f32(&mut data, 0x74, 60.0);
    write_f32(&mut data, 0x78, 3.0);
    write_f32(&mut data, 0x7c, 90.0);
    write_f32(&mut data, 0x80, 150.0);

    for (i, (height, exposure, rle)) in [
        (0.125, 4.0, [0x82, 0x03, 0x83]),
        (0.250, 2.0, [0x01, 0x86, 0x01]),
        (0.375, 1.5, [0x04, 0x81, 0x03]),
    ]
    .into_iter()
    .enumerate()
    {
        let record = LAYER_TABLE + i * LAYER_RECORD_SIZE;
        let pixels = LAYER_DATA + i * 3;
        write_f32(&mut data, record, height);
        write_f32(&mut data, record + 4, exposure);
        write_u32(&mut data, record + 12, pixels as u32);
        write_u32(&mut data, record + 16, rle.len() as u32);
        data[pixels..pixels + rle.len()].copy_from_slice(&rle);
    }

    write_u32(&mut data, PREVIEW_HEADER, 32);
    write_u32(&mut data, PREVIEW_HEADER + 4, 16);
    write_u32(&mut data, PREVIEW_HEADER + 8, PREVIEW_DATA as u32);
    write_u32(&mut data, PREVIEW_HEADER + 12, 8);
    data.extend_from_slice(&[0x20, 0xf8, 0xff, 0, 0x3f, 0, 0xff, 0]);
    data
}

async fn load_photon(data: &[u8]) -> anyhow::Result<Arc<Model>> {
    static CONFIG: OnceCell<()> = OnceCell::const_new();
    CONFIG
        .get_or_init(|| async {
            let dir = tempdir().unwrap();
            let path = dir.path().join("config.toml");
            std::fs::write(&path, include_str!("../../../config.example.toml")).unwrap();
            config::load(path.to_str().unwrap()).await.unwrap();
        })
        .await;

    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.photon");
    std::fs::write(&path, data).unwrap();
    load_model(path).await
}

#[tokio::test]
async fn photon_decodes_each_layer_to_grayscale_png() {
    let model = load_photon(&photon_file()).await.unwrap();

    assert_eq!(model.model_meta.file_name.as_deref(), Some("sample.photon"));
    assert_eq!(model.model_meta.total_layer_count, 3);
    assert_eq!(model.model_meta.layer_height, Some(0.125));
    for (name, expected) in [
        ("0.png", [255, 255, 0, 0, 0, 255, 255, 255]),
        ("1.png", [0, 255, 255, 255, 255, 255, 255, 0]),
        ("2.png", [0, 0, 0, 0, 255, 0, 0, 0]),
    ] {
        let layer = image::open(model.working_dir.path().join(name))
            .unwrap()
            .into_luma8();
        assert_eq!(layer.dimensions(), (4, 2));
        assert_eq!(layer.as_raw().as_slice(), expected);
    }
}

#[tokio::test]
async fn photon_generates_layer_exposure_and_motion_commands() {
    let model = load_photon(&photon_file()).await.unwrap();
    let commands: Vec<_> = model.ir.iter().map(|timed| &timed.ir).collect();

    assert_eq!(commands.len(), 24);
    assert_eq!(*commands[0], PrintingIR::TurnUV(false));
    assert_eq!(*commands[1], PrintingIR::Home);
    for (layer, (file, exposure)) in [
        ("0.png", Duration::from_secs(4)),
        ("1.png", Duration::from_secs(2)),
        ("2.png", Duration::from_millis(1500)),
    ]
    .into_iter()
    .enumerate()
    {
        let start = 2 + layer * 6;
        assert_eq!(*commands[start], PrintingIR::ShowImage(file.into()));
        assert_eq!(*commands[start + 3], PrintingIR::TurnUV(true));
        assert_eq!(*commands[start + 4], PrintingIR::Wait(exposure));
        assert_eq!(*commands[start + 5], PrintingIR::TurnUV(false));
    }

    for (index, pos, speed, mode) in [
        (3, 5.125, 60.0, StepperPositioning::Absolute),
        (4, 0.125, 150.0, StepperPositioning::Absolute),
        (15, 3.375, 90.0, StepperPositioning::Absolute),
        (16, 0.375, 150.0, StepperPositioning::Absolute),
        (21, 5.0, 30.0, StepperPositioning::Relative),
        (
            22,
            f64::from(config::get_config().await.physical.machine_height),
            300.0,
            StepperPositioning::Absolute,
        ),
    ] {
        let PrintingIR::MoveZ(movement) = commands[index] else {
            panic!("expected Z move at step {index}, got {:?}", commands[index]);
        };
        assert_eq!(
            (movement.pos, movement.speed, &movement.positioning),
            (pos, speed, &mode)
        );
    }
    assert_eq!(*commands[20], PrintingIR::TurnUV(false));
    assert_eq!(*commands[23], PrintingIR::DisableSteppers);
}

#[tokio::test]
async fn photon_decodes_color_preview_with_repeated_pixels() {
    let model = load_photon(&photon_file()).await.unwrap();
    let preview = image::open(model.model_preview.as_ref().unwrap())
        .unwrap()
        .into_rgb8();
    assert_eq!(preview.dimensions(), (32, 16));

    let [r, g, b] = preview.get_pixel(16, 2).0;
    assert!(
        r > 240 && g < 15 && b < 15,
        "expected red, got {r}, {g}, {b}"
    );
    let [r, g, b] = preview.get_pixel(16, 13).0;
    assert!(
        r < 15 && g < 15 && b > 240,
        "expected blue, got {r}, {g}, {b}"
    );
}

#[tokio::test]
async fn photon_keeps_layers_when_preview_cannot_be_decoded() {
    let mut data = photon_file();
    write_u32(&mut data, PREVIEW_HEADER + 12, 2);

    let model = load_photon(&data).await.unwrap();
    assert!(model.model_preview.is_none());
    assert_eq!(model.model_meta.total_layer_count, 3);
    assert!(model.working_dir.path().join("2.png").is_file());
}

#[tokio::test]
async fn photon_rejects_truncated_header_table_and_layer_data() {
    let data = photon_file();
    for (size, expected) in [
        (107, "file is smaller than Photon header"),
        (LAYER_DATA - 1, "layer table outside file"),
        (LAYER_DATA + 8, "layer 2 data outside file"),
    ] {
        let error = load_photon(&data[..size]).await.unwrap_err();
        assert!(error.to_string().contains(expected), "{error:#}");
    }
}

#[tokio::test]
async fn photon_rejects_rle_that_does_not_match_the_layer_dimensions() {
    for (record, expected) in [
        (0x80, "RLE record has zero length"),
        (0x81, "RLE ended at 7 pixels, expected 8"),
        (0x83, "RLE overflow: decoded 9, expected 8"),
    ] {
        let mut data = photon_file();
        data[LAYER_DATA] = record;

        let error = load_photon(&data).await.unwrap_err();
        assert!(error.to_string().contains(expected), "{error:#}");
    }
}
