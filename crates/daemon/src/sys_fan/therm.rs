use std::io::{Error, ErrorKind};
use tokio::fs;

/// Get current cpu temp in celsius
pub async fn get_temp() -> Result<i32, Error> {
    let input = fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").await?;
    parse_temp(&input)
}

fn parse_temp(input: &str) -> Result<i32, Error> {
    let mut temp = input
        .trim()
        .parse::<i32>()
        .map_err(|e| Error::new(ErrorKind::InvalidData, e))?;

    if temp > 200 {
        temp /= 1000;
    }

    Ok(temp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_a_sysfs_reading_to_degrees_celsius() {
        assert_eq!(parse_temp(" 55000\n").unwrap(), 55);
        assert_eq!(parse_temp("55\n").unwrap(), 55);
    }

    #[test]
    fn invalid_sensor_data_is_not_treated_as_a_valid_temperature() {
        for input in ["", "unavailable\n", "12 000\n"] {
            assert_eq!(
                parse_temp(input).unwrap_err().kind(),
                ErrorKind::InvalidData
            );
        }
    }
}
