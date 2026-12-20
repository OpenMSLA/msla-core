use super::*;
use actix_web::{http::StatusCode, test};
use msla_core::types::{
    model::{GlobalPrintingMeta, Model, ir::PrintingIR},
    printer_manager::{PrintingError, PrintingTaskMeta},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use tempfile::tempdir;
use tokio::sync::{mpsc, watch};

fn state(
    initial: PrinterState,
) -> (
    web::Data<RESTPrinterState>,
    watch::Sender<PrinterState>,
    mpsc::Receiver<PrinterCommand>,
) {
    let (state_tx, state) = watch::channel(initial);
    let (command_tx, command_rx) = mpsc::channel(1);
    (
        web::Data::new(RESTPrinterState { state, command_tx }),
        state_tx,
        command_rx,
    )
}

fn print_meta(model: Weak<Model>) -> PrintingTaskMeta {
    let now = Instant::now();
    PrintingTaskMeta {
        printing_layer: 2,
        current_ir_index: 0,
        current_ir_elapsed: now,
        total_elapsed: now,
        model,
    }
}

#[actix_web::test]
async fn move_to_sends_position_and_accepts_speed_limits() {
    let (data, _, mut commands) = state(PrinterState::Idle);
    let app = test::init_service(App::new().app_data(data).service(move_to)).await;

    for speed in [0.5, 300.0] {
        let request = test::TestRequest::post()
            .uri("/move-to")
            .set_json(json!({"pos": 12.5, "speed": speed}))
            .to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::CREATED
        );
        assert!(matches!(
            commands.try_recv().unwrap(),
            PrinterCommand::MoveTo { pos, speed: actual } if pos == 12.5 && actual == speed
        ));
    }
}

#[actix_web::test]
async fn move_to_rejects_out_of_range_speed_without_sending_commands() {
    let (data, _, mut commands) = state(PrinterState::Idle);
    let app = test::init_service(App::new().app_data(data).service(move_to)).await;

    for speed in [0.49, 300.01] {
        let request = test::TestRequest::post()
            .uri("/move-to")
            .set_json(json!({"pos": 12.5, "speed": speed}))
            .to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::BAD_REQUEST
        );
        assert!(matches!(
            commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }
}

#[actix_web::test]
async fn busy_printer_rejects_manual_controls_but_accepts_abort() {
    let (data, _, mut commands) = state(PrinterState::Busy);
    let app = test::init_service(
        App::new()
            .app_data(data)
            .service(home)
            .service(dis_stepper)
            .service(move_to)
            .service(abort_print),
    )
    .await;

    for uri in ["/home", "/disable-stepper", "/move-to"] {
        let request = test::TestRequest::post()
            .uri(uri)
            .set_json(json!({"pos": 12.5, "speed": 60.0}))
            .to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::CONFLICT
        );
        assert!(matches!(
            commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }

    let request = test::TestRequest::post().uri("/abort").to_request();
    assert_eq!(
        test::call_service(&app, request).await.status(),
        StatusCode::CREATED
    );
    assert!(matches!(
        commands.try_recv().unwrap(),
        PrinterCommand::Abort
    ));
}

#[actix_web::test]
async fn pause_and_resume_require_matching_print_states() {
    let meta = print_meta(Weak::new());
    let (data, state_tx, mut commands) = state(PrinterState::Idle);
    let app = test::init_service(App::new().app_data(data).service(pause).service(resume)).await;

    for uri in ["/pause", "/resume"] {
        let request = test::TestRequest::post().uri(uri).to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::CONFLICT
        );
        assert!(matches!(
            commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }

    for (printer_state, accepted, rejected) in [
        (PrinterState::Printing(meta.clone()), "/pause", "/resume"),
        (PrinterState::Paused(meta), "/resume", "/pause"),
    ] {
        state_tx.send(printer_state).unwrap();
        let request = test::TestRequest::post().uri(rejected).to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::CONFLICT
        );
        assert!(matches!(
            commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));

        let request = test::TestRequest::post().uri(accepted).to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::CREATED
        );
        assert!(matches!(
            (accepted, commands.try_recv().unwrap()),
            ("/pause", PrinterCommand::Pause) | ("/resume", PrinterCommand::Resume)
        ));
    }
}

#[actix_web::test]
async fn abort_returns_server_error_when_command_receiver_is_closed() {
    let (data, _, commands) = state(PrinterState::Idle);
    drop(commands);
    let app = test::init_service(App::new().app_data(data).service(abort_print)).await;

    let request = test::TestRequest::post().uri("/abort").to_request();
    assert_eq!(
        test::call_service(&app, request).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

fn upload_request(name: &str) -> test::TestRequest {
    test::TestRequest::post()
        .uri("/start")
        .insert_header(("Content-Type", "multipart/form-data; boundary=msla-test"))
        .set_payload(format!(
            "--msla-test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\r\nnot a model\r\n--msla-test--\r\n"
        ))
}

#[actix_web::test]
async fn start_rejects_invalid_uploads_without_sending_commands() {
    let (data, state_tx, mut commands) = state(PrinterState::Idle);
    let app = test::init_service(App::new().app_data(data).service(start_print)).await;

    for name in ["model.txt", "model.zip"] {
        let response = test::call_service(&app, upload_request(name).to_request()).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(matches!(
            commands.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }

    state_tx.send(PrinterState::Busy).unwrap();
    let response = test::call_service(&app, upload_request("model.zip").to_request()).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(matches!(
        commands.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

#[actix_web::test]
async fn status_reports_progress_from_the_current_model() {
    let model = Arc::new(Model::new(
        vec![PrintingIR::Wait(Duration::from_secs(4)).to_timed_ir()],
        GlobalPrintingMeta {
            file_name: Some("sample.zip".to_owned()),
            total_layer_count: 5,
            ..Default::default()
        },
        Arc::new(tempdir().unwrap()),
        None,
    ));
    let (data, _, _) = state(PrinterState::Printing(print_meta(Arc::downgrade(&model))));
    let app = test::init_service(App::new().app_data(data).service(get_status)).await;

    let request = test::TestRequest::get().uri("/status").to_request();
    let response = test::call_service(&app, request).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = test::read_body_json(response).await;
    assert_eq!(body["state"], "printing");
    assert_eq!(body["current_status"]["current_layer"], 2);
    assert_eq!(body["current_status"]["current_ir_index"], 0);
    assert_eq!(body["current_status"]["current_ir_duration"], 4.0);
    assert_eq!(body["model_meta"]["name"], "sample.zip");
    assert_eq!(body["model_meta"]["total_layer_count"], 5);
    assert_eq!(body["model_meta"]["estimated_printing_time"], 4);
}

#[actix_web::test]
async fn status_reports_print_error_without_stale_progress() {
    let (data, _, _) = state(PrinterState::Error(PrintingError::new("motor stalled")));
    let app = test::init_service(App::new().app_data(data).service(get_status)).await;

    let request = test::TestRequest::get().uri("/status").to_request();
    let body: Value = test::call_and_read_body_json(&app, request).await;
    assert_eq!(body["state"], "error");
    assert!(body["error"].as_str().unwrap().contains("motor stalled"));
    assert!(body.get("current_status").is_none());
    assert!(body.get("model_meta").is_none());
}

#[actix_web::test]
async fn preview_is_served_only_for_an_active_or_paused_print() {
    let dir = Arc::new(tempdir().unwrap());
    let path = dir.path().join("preview.png");
    let image = image::RgbImage::from_pixel(1, 1, image::Rgb([255, 0, 0]));
    image.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let model = Arc::new(Model::new(Vec::new(), Default::default(), dir, Some(path)));
    let (data, state_tx, _) = state(PrinterState::Idle);
    let app = test::init_service(App::new().app_data(data).service(get_preview)).await;

    let request = || test::TestRequest::get().uri("/preview").to_request();
    assert_eq!(
        test::call_service(&app, request()).await.status(),
        StatusCode::BAD_REQUEST
    );

    let meta = print_meta(Arc::downgrade(&model));
    for printer_state in [
        PrinterState::Printing(meta.clone()),
        PrinterState::Paused(meta),
    ] {
        state_tx.send(printer_state).unwrap();
        let response = test::call_service(&app, request()).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(test::read_body(response).await.as_ref(), bytes);
    }

    drop(model);
    assert_eq!(
        test::call_service(&app, request()).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[actix_web::test]
async fn idle_manual_controls_enqueue_distinct_commands() {
    let (data, _, mut commands) = state(PrinterState::Idle);
    let app =
        test::init_service(App::new().app_data(data).service(home).service(dis_stepper)).await;
    for route in ["/home", "/disable-stepper"] {
        let request = test::TestRequest::post().uri(route).to_request();
        assert_eq!(
            test::call_service(&app, request).await.status(),
            StatusCode::CREATED
        );
        assert!(matches!(
            (route, commands.try_recv().unwrap()),
            ("/home", PrinterCommand::Home) | ("/disable-stepper", PrinterCommand::DisableStepper)
        ));
    }
}

#[actix_web::test]
async fn move_with_missing_fields_is_not_queued() {
    let (data, _, mut commands) = state(PrinterState::Idle);
    let app = test::init_service(App::new().app_data(data).service(move_to)).await;
    let request = test::TestRequest::post()
        .uri("/move-to")
        .set_json(json!({"pos": 12.5}))
        .to_request();
    assert_eq!(
        test::call_service(&app, request).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert!(matches!(
        commands.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

#[cfg(target_os = "windows")]
#[actix_web::test]
async fn rest_move_to_reaches_the_printer_manager_and_moves_the_axis() {
    use crate::{
        lcd::LCDController,
        peripheral::PeripheralController,
        printer_manager::PrinterManager,
    };

    let (data, state_tx, commands) = state(PrinterState::Idle);
    let mut states = state_tx.subscribe();
    let peripheral = PeripheralController::new().await.unwrap();
    let lcd = LCDController::new().await.unwrap();
    let mut manager = PrinterManager::new(commands, state_tx, peripheral.clone(), lcd);
    let app = test::init_service(App::new().app_data(data).service(move_to)).await;

    tokio::time::timeout(Duration::from_secs(5), async {
        tokio::select! {
            result = manager.run() => panic!("printer manager exited: {result:?}"),
            _ = async {
                let request = test::TestRequest::post()
                    .uri("/move-to")
                    .set_json(json!({"pos": 12.5, "speed": 60.0}))
                    .to_request();
                assert_eq!(test::call_service(&app, request).await.status(), StatusCode::CREATED);
                states.changed().await.unwrap();
                states.wait_for(|state| matches!(state, PrinterState::Idle)).await.unwrap();
            } => {},
        }
    })
    .await
    .expect("move command timed out");

    assert_eq!(peripheral.get_physical_state().await.unwrap().z_pos, 12.5);
}
