//! Tables of figures that pages show and that anyone may download: each is written as a table on its page,
//! and as a CSV file and a JSON file with the bare numbers.

use crate::csv;
use crate::json;
use crate::json::Json;
use crate::markdown;
use crate::markdown::Block;

/// One value in a table. A number is held as a whole number of its smallest part, so nothing is ever rounded
/// by the way it is stored.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    /// `value` divided by ten to the power of `places`, as 135 with 1 place is 13.5.
    Decimal { value: i64, places: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    /// The name of its files, as in `/data/NAME.csv`.
    pub name: String,
    pub title: String,
    pub description: String,
    pub header: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// A whole number with a comma between each three digits, as people write it: `1,234,567`.
pub fn whole(value: i64) -> String {
    let digits = if value < 0 { format!("{}", -(value as i128)) } else { format!("{value}") };
    let bytes = digits.as_bytes();
    let mut out = String::new();
    if value < 0 {
        out.push('-');
    }
    let mut i = 0;
    while i < bytes.len() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// A number with a fixed count of digits after the point, with no commas: `-13.50`.
pub fn fixed(value: i64, places: u32) -> String {
    if places == 0 {
        return format!("{value}");
    }
    let mut scale: i128 = 1;
    let mut i = 0;
    while i < places {
        scale *= 10;
        i += 1;
    }
    let magnitude = if value < 0 { -(value as i128) } else { value as i128 };
    let mut fraction = format!("{}", magnitude % scale);
    while (fraction.len() as u32) < places {
        fraction.insert(0, '0');
    }
    format!("{}{}.{}", if value < 0 { "-" } else { "" }, magnitude / scale, fraction)
}

/// A number with a fraction as people read it: commas in its whole part, and no zeros at the end of its
/// fraction, so 13.50 is `13.5` and 14.00 is `14`.
pub fn decimal(value: i64, places: u32) -> String {
    let text = fixed(value, places);
    let (whole_part, fraction) = match text.split_once('.') {
        Some((whole_part, fraction)) => (whole_part, fraction.trim_end_matches('0')),
        None => (text.as_str(), ""),
    };
    let negative = whole_part.starts_with('-');
    let digits: i64 = match whole_part.trim_start_matches('-').parse::<i64>() {
        Ok(digits) => digits,
        Err(_) => 0,
    };
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&whole(digits));
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

impl Cell {
    /// The value as a page shows it.
    pub fn shown(&self) -> String {
        match self {
            Cell::Text(text) => text.clone(),
            Cell::Decimal { value, places } => decimal(*value, *places),
        }
    }

    /// The value as a data file has it: a bare number.
    pub fn raw(&self) -> String {
        match self {
            Cell::Text(text) => text.clone(),
            Cell::Decimal { value, places } => fixed(*value, *places),
        }
    }

    fn json(&self) -> Json {
        match self {
            Cell::Text(text) => json::text(text),
            Cell::Decimal { value: _, places: _ } => Json::Decimal(self.raw()),
        }
    }
}

impl Dataset {
    /// The table as a page shows it. A header or a text cell may hold inline Markdown.
    pub fn table(&self) -> Block {
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in &self.rows {
            let mut shown: Vec<String> = Vec::new();
            for cell in row {
                shown.push(cell.shown());
            }
            rows.push(shown);
        }
        markdown::table(self.header.clone(), rows)
    }

    /// The same with only some of its columns, in the order asked for.
    pub fn table_of(&self, columns: &[String]) -> Result<Block, String> {
        let mut places: Vec<usize> = Vec::new();
        for column in columns {
            match self.header.iter().position(|name| name == column) {
                Some(place) => places.push(place),
                None => return Err(format!("the table '{}' has no column called '{column}'", self.name)),
            }
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in &self.rows {
            let mut shown: Vec<String> = Vec::new();
            for place in &places {
                shown.push(row[*place].shown());
            }
            rows.push(shown);
        }
        Ok(markdown::table(columns.to_vec(), rows))
    }

    pub fn csv(&self) -> String {
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in &self.rows {
            let mut raw: Vec<String> = Vec::new();
            for cell in row {
                raw.push(cell.raw());
            }
            rows.push(raw);
        }
        csv::write(&self.header, &rows)
    }

    /// The table as JSON: what it is, its columns, and each row as a list in the columns' order.
    pub fn json(&self, source: &str) -> String {
        let mut columns: Vec<Json> = Vec::new();
        for name in &self.header {
            columns.push(json::text(name));
        }
        let mut rows: Vec<Json> = Vec::new();
        for row in &self.rows {
            let mut cells: Vec<Json> = Vec::new();
            for cell in row {
                cells.push(cell.json());
            }
            rows.push(Json::List(cells));
        }
        json::pretty(&json::object(vec![
            ("name", json::text(&self.name)),
            ("title", json::text(&self.title)),
            ("description", json::text(&self.description)),
            ("source", json::text(source)),
            ("columns", Json::List(columns)),
            ("rows", Json::List(rows)),
        ]))
    }

    /// Whether every row has a cell for each column.
    pub fn is_rectangular(&self) -> bool {
        for row in &self.rows {
            if row.len() != self.header.len() {
                return false;
            }
        }
        !self.header.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers() {
        assert_eq!(whole(0), "0");
        assert_eq!(whole(999), "999");
        assert_eq!(whole(1000), "1,000");
        assert_eq!(whole(1234567), "1,234,567");
        assert_eq!(whole(-1234), "-1,234");
        assert_eq!(whole(i64::MIN), "-9,223,372,036,854,775,808");
        assert_eq!(fixed(1350, 2), "13.50");
        assert_eq!(fixed(-5, 2), "-0.05");
        assert_eq!(fixed(7, 0), "7");
        assert_eq!(fixed(i64::MIN, 2), "-92233720368547758.08");
        assert_eq!(decimal(1350, 2), "13.5");
        assert_eq!(decimal(1400, 2), "14");
        assert_eq!(decimal(123456789, 3), "123,456.789");
        assert_eq!(decimal(-50, 2), "-0.5");
        assert_eq!(decimal(5, 0), "5");
    }

    #[test]
    fn a_dataset_in_each_form() {
        let set = Dataset {
            name: String::from("sample"),
            title: String::from("A sample"),
            description: String::from("Two rows."),
            header: vec![String::from("Size (kWh)"), String::from("Count"), String::from("Note")],
            rows: vec![
                vec![Cell::Decimal { value: 135, places: 1 }, Cell::Decimal { value: 1200, places: 0 }, Cell::Text(String::from("a, b"))],
                vec![Cell::Decimal { value: 100, places: 1 }, Cell::Decimal { value: 3, places: 0 }, Cell::Text(String::new())],
            ],
        };
        assert!(set.is_rectangular());
        assert_eq!(
            set.table(),
            markdown::table(
                set.header.clone(),
                vec![
                    vec![String::from("13.5"), String::from("1,200"), String::from("a, b")],
                    vec![String::from("10"), String::from("3"), String::new()],
                ],
            )
        );
        assert_eq!(set.csv(), "Size (kWh),Count,Note\r\n13.5,1200,\"a, b\"\r\n10.0,3,\r\n");
        let json = set.json("https://example.org/tables/a/");
        assert!(json.contains("\"columns\": [\n    \"Size (kWh)\","), "{json}");
        assert!(json.contains("[\n      13.5,\n      1200,\n      \"a, b\"\n    ]"), "{json}");
        let mut ragged = set.clone();
        ragged.rows[1].pop();
        assert!(!ragged.is_rectangular());
    }
}
