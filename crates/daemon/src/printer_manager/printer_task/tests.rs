use super::*;
use msla_core::types::model::ir::ZMoving;
use std::{future::Future, time::Duration};
use tempfile::tempdir;
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};

async fn task(
    steps: Vec<PrintingIR>,
) -> (
    PrinterTask,
    watch::Receiver<PrinterState>,
    PeripheralController,
) {
    let peripheral = PeripheralController::new().await.unwrap();
    let (state_sender, state_rx) = watch::channel(PrinterState::Idle);
    let now = Instant::now();
    let task = PrinterTask {
        printing_model: Arc::new(Model::new(
            steps.iter().map(PrintingIR::to_timed_ir).collect(),
            Default::default(),
            Arc::new(tempdir().unwrap()),
            None,
        )),
        current_layer: 0,
        current_ir_index: 0,
        current_ir_elapsed: now,
        total_elapsed: now,
        state: PrinterState::Idle,
        state_sender,
        peripheral_controller: peripheral.clone(),
        lcd_controller: LCDController::new().await.unwrap(),
        z_level_offset: 1.25,
        pause_position_context: 0.0,
        current_pause_duration: None,
    };
    (task, state_rx, peripheral)
}

async fn load_test_config() -> f64 {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    tokio::fs::write(&path, include_str!("../../../../../config.example.toml"))
        .await
        .unwrap();
    config::load(path.to_str().unwrap()).await.unwrap();
    f64::from(config::get_config().await.physical.machine_height)
}

async fn run_with_deadline(run: impl Future<Output = ()>) {
    timeout(Duration::from_secs(5), run)
        .await
        .expect("print task timed out");
}

#[tokio::test]
async fn completes_a_print_with_absolute_and_relative_moves() {
    let (mut task, state, peripheral) = task(vec![
        PrintingIR::MoveZ(ZMoving::new(6.0, 60.0, StepperPositioning::Absolute)),
        PrintingIR::MoveZ(ZMoving::new(-2.0, 60.0, StepperPositioning::Relative)),
        PrintingIR::TurnUV(true),
        PrintingIR::TurnUV(false),
    ])
    .await;
    let (_commands, receiver) = mpsc::channel(1);
    let (_abort, abort_receiver) = oneshot::channel();

    run_with_deadline(task.run(receiver, abort_receiver)).await;

    assert!(matches!(*state.borrow(), PrinterState::Finished { .. }));
    let physical = peripheral.get_physical_state().await.unwrap();
    assert_eq!(physical.z_pos, 5.25);
    assert!(!physical.uv_state);
}

#[tokio::test]
async fn aborting_an_exposure_turns_uv_off_and_parks_the_axis() {
    let machine_height = load_test_config().await;
    let (mut task, mut state, peripheral) = task(vec![
        PrintingIR::TurnUV(true),
        PrintingIR::Wait(Duration::from_secs(60)),
        PrintingIR::MoveZ(ZMoving::new(6.0, 60.0, StepperPositioning::Absolute)),
    ])
    .await;
    let (_commands, receiver) = mpsc::channel(1);
    let (abort, abort_receiver) = oneshot::channel();

    run_with_deadline(async {
        tokio::join!(task.run(receiver, abort_receiver), async {
            state
                .wait_for(
                    |s| matches!(s, PrinterState::Printing(meta) if meta.current_ir_index == 1),
                )
                .await
                .unwrap();
            assert!(peripheral.get_physical_state().await.unwrap().uv_state);
            abort.send(()).unwrap();
        });
    })
    .await;

    assert!(matches!(*state.borrow(), PrinterState::Aborted));
    let physical = peripheral.get_physical_state().await.unwrap();
    assert!(!physical.uv_state);
    assert_eq!(physical.z_pos, machine_height);
}

#[tokio::test]
async fn failed_step_stops_exposure_without_executing_later_commands() {
    let (mut task, state, peripheral) = task(vec![
        PrintingIR::TurnUV(true),
        PrintingIR::ForceErr("test failure".to_owned()),
        PrintingIR::MoveZ(ZMoving::new(6.0, 60.0, StepperPositioning::Absolute)),
    ])
    .await;
    let (_commands, receiver) = mpsc::channel(1);
    let (_abort, abort_receiver) = oneshot::channel();

    run_with_deadline(task.run(receiver, abort_receiver)).await;

    assert!(
        matches!(&*state.borrow(), PrinterState::Error(err) if err.to_string().contains("test failure"))
    );
    let physical = peripheral.get_physical_state().await.unwrap();
    assert!(!physical.uv_state);
    assert_eq!(physical.z_pos, 0.0);
}

#[tokio::test]
async fn paused_task_waits_for_resume_before_executing_the_model() {
    let machine_height = load_test_config().await;
    let (mut task, mut state, peripheral) = task(vec![PrintingIR::MoveZ(ZMoving::new(
        6.0,
        60.0,
        StepperPositioning::Absolute,
    ))])
    .await;
    let (commands, receiver) = mpsc::channel(1);
    let (_abort, abort_receiver) = oneshot::channel();
    commands.send(PrinterTaskCommand::Pause).await.unwrap();

    run_with_deadline(async {
        tokio::join!(task.run(receiver, abort_receiver), async {
            state
                .wait_for(|s| matches!(s, PrinterState::Paused(_)))
                .await
                .unwrap();
            let physical = peripheral.get_physical_state().await.unwrap();
            assert_eq!(physical.z_pos, machine_height);
            assert!(!physical.uv_state);
            commands.send(PrinterTaskCommand::Resume).await.unwrap();
        });
    })
    .await;

    assert!(matches!(*state.borrow(), PrinterState::Finished { .. }));
    assert_eq!(peripheral.get_physical_state().await.unwrap().z_pos, 7.25);
}

#[tokio::test]
async fn loss_of_command_channel_during_pause_is_reported_as_a_print_error() {
    load_test_config().await;
    let (mut task, mut state, peripheral) = task(vec![PrintingIR::TurnUV(true)]).await;
    let (commands, receiver) = mpsc::channel(1);
    let (_abort, abort_receiver) = oneshot::channel();
    commands.send(PrinterTaskCommand::Pause).await.unwrap();

    run_with_deadline(async {
        tokio::join!(task.run(receiver, abort_receiver), async {
            state
                .wait_for(|s| matches!(s, PrinterState::Paused(_)))
                .await
                .unwrap();
            drop(commands);
        });
    })
    .await;

    assert!(matches!(*state.borrow(), PrinterState::Error(_)));
    assert!(!peripheral.get_physical_state().await.unwrap().uv_state);
}

#[tokio::test]
async fn losing_control_between_steps_stops_exposure_and_reports_an_error() {
    let (mut task, mut state, peripheral) = task(vec![
        PrintingIR::TurnUV(true),
        PrintingIR::Wait(Duration::from_millis(10)),
        PrintingIR::TurnUV(false),
    ])
    .await;
    let (commands, receiver) = mpsc::channel::<PrinterTaskCommand>(1);
    let (_abort, abort_receiver) = oneshot::channel();

    run_with_deadline(async {
        tokio::join!(task.run(receiver, abort_receiver), async {
            state
                .wait_for(
                    |s| matches!(s, PrinterState::Printing(meta) if meta.current_ir_index == 1),
                )
                .await
                .unwrap();
            assert!(peripheral.get_physical_state().await.unwrap().uv_state);
            drop(commands);
        });
    })
    .await;

    assert!(!peripheral.get_physical_state().await.unwrap().uv_state);
    assert!(matches!(*state.borrow(), PrinterState::Error(_)));
}
