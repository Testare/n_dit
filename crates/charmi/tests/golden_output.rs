use std::{num::NonZero, sync::{LazyLock, mpsc}, time::Duration};

use bevy::{app::ScheduleRunnerPlugin, prelude::*, render::{gpu_readback::{Readback, ReadbackComplete}, render_resource::AsBindGroup, storage::ShaderBuffer}, shader::ShaderRef};
use charmi::{CharCell, CharmiImage, CharmiImageSprite, CharmiRenderPlugin, MainView, MaterialCh, MaterialChPlugin, TransformCh, ViewCh, WaitForPipelines};


static EXPECTED: LazyLock<CharmiImage> = LazyLock::new(|| 
    CharmiImage::build_sized(20, 5)
        .skip_lines(2)
        .skip_cells(10)
        .fg(3)
        .bg(1)
        .add_text("✓")
        .build());
#[derive(Asset, Debug, Clone, AsBindGroup, TypePath)]
pub struct RainbowTextBoxMaterialCh {
    pub text: String,
    #[storage(0, visibility(compute))]
    pub text_buffer: Handle<ShaderBuffer>,
}

impl MaterialCh for RainbowTextBoxMaterialCh {
    fn shader() -> ShaderRef {
        "shaders/textbox.wesl".into()
    }
}

#[derive(Resource)]
struct TestResults(mpsc::Sender<CharmiImage>);

#[test]
fn golden_output() {
    let mut app = App::new();
    let (tx, rx) = mpsc::channel();
    app.insert_resource(TestResults(tx));
    app.add_plugins(
        (
            TaskPoolPlugin::default(),
            ScheduleRunnerPlugin::default(),
            CharmiRenderPlugin,
            MaterialChPlugin::<RainbowTextBoxMaterialCh>::default(),

        ))
        .add_systems(Startup, sys_golden_output_setup);

    // Removing this causes shader issues allocation issues
    let min_time = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(1500));
    });
    app.run();
    let image_result: CharmiImage = match rx.recv_timeout(Duration::from_secs(10)) {
        Err(timeout_err) => panic!("Timeout error: {timeout_err:?}"),
        Ok(image_result) => image_result,
    };
    // Write out ansi
    let _ = image_result.write_out_ansi(std::io::stdout(), None);
    assert_eq!(*EXPECTED, image_result);
    println!("\n\n\n\n\nhey\n");
    let _ = min_time.join();
}

fn sys_golden_output_setup(
    mut commands: Commands,
    mut ast_buffers: ResMut<Assets<ShaderBuffer>>,
    mut ast_mat_textbox: ResMut<Assets<RainbowTextBoxMaterialCh>>,
) {
    let main_view_size = UVec2{ x: 20, y: 5};
    let main_view = ViewCh::new(100, main_view_size, ast_buffers.as_mut());
    let checkmark = CharmiImage::build_sized(1, 1)
        .fg(3)
        .bg(1)
        .add_text("✓")
        .build();

    // Spawn
    commands
        .spawn((
        CharmiImageSprite { image: checkmark },
        TransformCh {
            scale: UVec2 { x: 1, y: 1 },
            position: IVec3 { x: 10, y: 2, z: 10 },
        },
        ));
    // Spawn view
    commands
        .spawn((
            MainView,
            Readback::buffer(main_view.buffer().clone()),
            WaitForPipelines::new()
                .wait_for::<CharmiImageSprite>()
                .wait_for::<RainbowTextBoxMaterialCh>(),
            main_view,
            TransformCh {
                scale: main_view_size,
                position: IVec3 { x: 0, y: 0, z: 0 },
            },
        ))
        .observe(
            |trigger: On<ReadbackComplete>, mut commands: Commands, res_test_result: ResMut<TestResults>| {
                let charmi: CharmiImage = CharmiImage::from(trigger.event());
                let empty: CharCell = CharCell::new_chfgbg(' ', 15, 0);
                if charmi.cells().iter().all(|cell|*cell == empty) {
                    // Image is blank, do not send yet
                } else {
                    if let Err(e) = res_test_result.0.send(charmi) {
                        println!("Error sending charmi: {e:?}");
                        unsafe { // Safety: 1 != 0
                            commands.write_message(AppExit::Error(NonZero::new_unchecked(1)));
                        }
                    } else {
                        commands.write_message(AppExit::Success);
                    }
                }
            },
        );
}
