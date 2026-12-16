//! Dev only (`--features demo`): PHASER as a standalone app, for screenshots.
fn main() {
    nih_plug::nih_export_standalone::<phaser::Phaser>();
}
