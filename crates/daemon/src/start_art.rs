use colored::Colorize;

/// Prints the OpenMSLA firmware startup ASCII art and version banner.
pub fn print_start_art() {
    println!(
        "{}",
        "
   ____                   __  __  _____ _               
  / __ \\                 |  \\/  |/ ____| |        /\\    
 | |  | |_ __   ___ _ __ | \\  / | (___ | |       /  \\   
 | |  | | '_ \\ / _ \\ '_ \\| |\\/| |\\___ \\| |      / /\\ \\  
 | |__| | |_) |  __/ | | | |  | |____) | |____ / ____ \\ 
  \\____/| .__/ \\___|_| |_|_|  |_|_____/|______/_/    \\_\\
        | |                                             
        |_|    
"
        .bold()
    );

    println!(
        "{} ver. {}",
        "OpenMSLA Firmware".bold(),
        env!("CARGO_PKG_VERSION")
    );
    println!("{}: https://github.com/OpenMSLA", "GitHub".bold());
    println!();
}
