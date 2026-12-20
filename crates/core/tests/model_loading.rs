use msla_core::{
    model_parser::load_model,
    types::{model::ir::PrintingIR, peripheral::StepperPositioning},
};
use std::{fs::File, io::Write, path::Path, time::Duration};
use tempfile::tempdir;
use zip::{ZipWriter, write::SimpleFileOptions};

fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for &(name, data) in files {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[tokio::test]
async fn loads_zip_model_with_layer_metadata_and_timed_commands() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.zip");
    write_zip(
        &path,
        &[
            ("run.gcode", b"; layerHeight:0.05\n; totalLayer:1\nG28\nM6054 \"layer1.png\"\nM106 S255\nG4 P1500\nM106 S0\nM6054 \"layer2.png\"\nG4 S1\n"),
            ("layer1.png", b"layer one"),
            ("layer2.png", b"layer two"),
            ("preview.png", b"preview"),
        ],
    );

    let model = load_model(path).await.unwrap();
    assert_eq!(model.model_meta.file_name.as_deref(), Some("sample.zip"));
    assert_eq!(model.model_meta.total_layer_count, 2);
    assert_eq!(model.model_meta.layer_height, Some(0.05));
    assert_eq!(model.model_meta.estimated_printing_time, 3);
    assert_eq!(
        model
            .ir
            .iter()
            .map(|command| command.ir.clone())
            .collect::<Vec<_>>(),
        [
            PrintingIR::Home,
            PrintingIR::ShowImage("layer1.png".into()),
            PrintingIR::TurnUV(true),
            PrintingIR::Wait(Duration::from_millis(1500)),
            PrintingIR::TurnUV(false),
            PrintingIR::ShowImage("layer2.png".into()),
            PrintingIR::Wait(Duration::from_secs(1)),
        ]
    );
    assert_eq!(model.ir[0].estimated_remaining, Duration::from_millis(3300));
    assert_eq!(model.ir[3].estimated_remaining, Duration::from_millis(2900));
    assert_eq!(
        std::fs::read(model.working_dir.path().join("layer2.png")).unwrap(),
        b"layer two"
    );
    assert_eq!(
        std::fs::read(model.model_preview.as_ref().unwrap()).unwrap(),
        b"preview"
    );
}

#[tokio::test]
async fn rejects_a_zip_without_print_instructions() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("missing-gcode.zip");
    write_zip(&path, &[("preview.png", b"preview")]);

    let error = load_model(path).await.unwrap_err();
    assert!(error.to_string().contains("Cannot open gcode file"));
}

#[tokio::test]
async fn rejects_invalid_gcode_in_zip_models() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad-command.zip");
    write_zip(&path, &[("run.gcode", b"G28\nG999\n")]);

    let error = load_model(path).await.unwrap_err();
    assert!(error.to_string().contains("G999"));
}

#[tokio::test]
async fn zip_gcode_preserves_positioning_mode_and_feed_rate() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("moves.zip");
    write_zip(
        &path,
        &[(
            "run.gcode",
            b"G90\nG0 Z8 F120\nG91\nG1 Z-3\nG1 X7 F600\nG90\nG0 Z10\n",
        )],
    );

    let model = load_model(path).await.unwrap();
    let moves: Vec<_> = model
        .ir
        .iter()
        .map(|command| match &command.ir {
            PrintingIR::MoveZ(m) => (
                m.pos,
                m.speed,
                m.positioning.clone(),
                m.before_pos,
                m.after_pos,
            ),
            ir => panic!("unexpected print command: {ir:?}"),
        })
        .collect();

    use StepperPositioning::{Absolute, Relative};
    assert_eq!(
        moves,
        [
            (8.0, 120.0, Absolute, 0.0, 8.0),
            (-3.0, 120.0, Relative, 8.0, 5.0),
            (10.0, 120.0, Absolute, 5.0, 10.0),
        ]
    );
    assert!(model.model_preview.is_none());
}

#[tokio::test]
async fn zip_gcode_skips_zero_dwell_and_rejects_invalid_dwell() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("dwell.zip");
    write_zip(&path, &[("run.gcode", b"G4 P0\nG4 S2\n")]);
    let model = load_model(&path).await.unwrap();
    assert_eq!(model.ir.len(), 1);
    assert_eq!(model.ir[0].ir, PrintingIR::Wait(Duration::from_secs(2)));

    for invalid in ["G4", "G4 X2", "G4 P-1", "G4 Snope"] {
        write_zip(&path, &[("run.gcode", invalid.as_bytes())]);
        assert!(load_model(&path).await.is_err(), "accepted {invalid}");
    }
}

#[tokio::test]
async fn rejects_corrupt_zip_archive() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("damaged.zip");
    std::fs::write(&path, b"PK\x03\x04").unwrap();

    let error = load_model(path).await.unwrap_err();
    assert!(error.to_string().contains("Cannot get .zip model metadata"));
}
