//! Regenerates the starter material set: `gen_materials --out <dir>`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = match args.as_slice() {
        [flag, dir] if flag == "--out" => dir,
        _ => {
            eprintln!("usage: gen_materials --out <dir>");
            std::process::exit(2);
        }
    };
    if let Err(e) = conventional_3d::starter::write_starter_set(std::path::Path::new(out)) {
        eprintln!("gen_materials: {e}");
        std::process::exit(1);
    }
    println!("wrote starter materials to {out}");
}
