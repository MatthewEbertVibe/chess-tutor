//! Gives the Windows program its icon and name.

fn main() {
    println!("cargo::rerun-if-changed=../blood/assets/tutor.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../blood/assets/tutor.ico")
        .set("ProductName", "Chess Tutor")
        .set("FileDescription", "Chess Tutor")
        .compile()
        .expect("the icon should compile");
}
