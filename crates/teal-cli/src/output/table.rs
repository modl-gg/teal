use console::style;

pub fn format_status(status: &str) -> String {
    match status {
        "HEALTHY" => style(status).green().to_string(),
        "UNHEALTHY" => style(status).yellow().to_string(),
        "CRASHED" => style(status).red().to_string(),
        "STARTING" => style(status).cyan().to_string(),
        "STOPPING" => style(status).yellow().to_string(),
        "STOPPED" => style(status).dim().to_string(),
        _ => status.to_string(),
    }
}

pub fn format_color(color: &str) -> String {
    match color {
        "blue" => style(color).blue().to_string(),
        "green" => style(color).green().to_string(),
        _ => color.to_string(),
    }
}
