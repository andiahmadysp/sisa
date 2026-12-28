use std::collections::{BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate};
use rust_xlsxwriter::{
    ExcelDateTime, Format, FormatAlign, Formula, Table, TableColumn, TableStyle, Workbook,
    Worksheet, XlsxError,
};

use crate::budget::{
    build_category_breakdown, counted_total, counts_in_report, is_fixed_bill, report_category,
    report_category_label,
};
use crate::models::{CategoryTotal, Entry, EntryFilter, ExportSheets, HistoryNameGroup};
use crate::money::{SisaError, format_rp};

const RUPIAH: &str = "\"Rp\"#,##0";
const DATE: &str = "dd mmm yyyy";

pub struct Export<'a> {
    pub title: String,
    pub filter: &'a EntryFilter,
    pub sheets: &'a ExportSheets,
    pub today: NaiveDate,
    /// Newest first, uncounted ones included when the filter keeps them.
    pub entries: &'a [Entry],
    /// Names of the counted entries, largest total first.
    pub by_name: Vec<HistoryNameGroup>,
    /// Month each date is reported under, which follows the budget start day.
    pub months: &'a HashMap<NaiveDate, NaiveDate>,
}

/// Workbook with one table per sheet, real dates and numbers, and names stored as plain text so
/// they can never run as formulas.
pub fn build(export: &Export) -> Result<Vec<u8>, SisaError> {
    write(export).map_err(|e| SisaError::Storage(format!("Excel export failed: {e}")))
}

fn write(export: &Export) -> Result<Vec<u8>, XlsxError> {
    let categories = build_category_breakdown(export.entries);
    let mut book = Workbook::new();
    summary_sheet(book.add_worksheet(), export)?;
    entries_sheet(book.add_worksheet(), export.entries)?;
    if export.sheets.by_category {
        category_sheet(book.add_worksheet(), export, &categories)?;
    }
    if export.sheets.by_month {
        month_sheet(book.add_worksheet(), export, &categories)?;
    }
    if export.sheets.by_name {
        name_sheet(book.add_worksheet(), &export.by_name)?;
    }
    book.save_to_buffer()
}

fn excel_date(date: NaiveDate) -> Result<ExcelDateTime, XlsxError> {
    ExcelDateTime::from_ymd(date.year() as u16, date.month() as u8, date.day() as u8)
}

fn parse_date(iso: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}

fn header(right: bool) -> Format {
    let format = Format::new()
        .set_bold()
        .set_font_color(0xFFFFFF)
        .set_background_color(0x12604F)
        .set_align(FormatAlign::VerticalCenter);
    if right {
        format.set_align(FormatAlign::Right)
    } else {
        format
    }
}

/// Turn the rows below row 0 into a filterable table and set the page up for reading and printing.
fn finish_table(
    sheet: &mut Worksheet,
    rows: usize,
    columns: &[(&str, f64, bool)],
) -> Result<(), XlsxError> {
    let table_columns: Vec<TableColumn> = columns
        .iter()
        .map(|(name, _, right)| {
            // The indent keeps right-aligned names clear of the filter button.
            let format = if *right {
                header(true).set_indent(2)
            } else {
                header(false)
            };
            TableColumn::new()
                .set_header(*name)
                .set_header_format(format)
        })
        .collect();
    let table = Table::new()
        .set_columns(&table_columns)
        .set_style(TableStyle::Light1);
    // A table needs at least one row under its header, even when nothing matched.
    sheet.add_table(0, 0, rows.max(1) as u32, columns.len() as u16 - 1, &table)?;
    for (col, (_, width, _)) in columns.iter().enumerate() {
        sheet.set_column_width(col as u16, *width)?;
    }
    sheet.set_row_height(0, 24)?;
    sheet.set_freeze_panes(1, 0)?;
    sheet.set_repeat_rows(0, 0)?;
    sheet.set_print_fit_to_pages(1, 0);
    Ok(())
}

fn name_width<'a>(names: impl Iterator<Item = &'a str>) -> f64 {
    names
        .map(|n| n.chars().count())
        .max()
        .unwrap_or(0)
        .clamp(18, 48) as f64
        + 2.0
}

fn summary_sheet(sheet: &mut Worksheet, export: &Export) -> Result<(), XlsxError> {
    let filter = export.filter;
    let label = Format::new().set_font_color(0x56655F);
    let value = Format::new().set_align(FormatAlign::Left);
    let strong = value.clone().set_bold().set_font_size(16);

    sheet.set_name("Summary")?;
    sheet.set_column_width(0, 24)?;
    sheet.set_column_width(1, 48)?;
    sheet.set_screen_gridlines(false);
    sheet.write_string_with_format(
        0,
        0,
        format!("Spending, {}", export.title),
        &Format::new().set_bold().set_font_size(18),
    )?;
    sheet.set_row_height(0, 30)?;

    sheet.write_string_with_format(2, 0, "Total spent", &label)?;
    let total = counted_total(export.entries);
    sheet.write_number_with_format(2, 1, total as f64, &strong.set_num_format(RUPIAH))?;
    sheet.set_row_height(2, 24)?;
    let counted = export
        .entries
        .iter()
        .filter(|e| counts_in_report(e))
        .count();
    sheet.write_string_with_format(3, 0, "Entries counted", &label)?;
    sheet.write_number_with_format(3, 1, counted as f64, &value)?;
    sheet.write_string_with_format(4, 0, "Entries not counted", &label)?;
    sheet.write_number_with_format(4, 1, (export.entries.len() - counted) as f64, &value)?;

    let dates = export
        .entries
        .iter()
        .filter_map(|e| parse_date(&e.spent_on));
    let day = |d: NaiveDate| d.format("%-d %b %Y").to_string();
    let first_and_last = match (dates.clone().min(), dates.max()) {
        (Some(first), Some(last)) => format!("{} – {}", day(first), day(last)),
        _ => "No entries".to_string(),
    };
    let categories = if filter.category_ids.is_empty() {
        "All".to_string()
    } else {
        let labels: Vec<&str> = filter
            .category_ids
            .iter()
            .map(|c| report_category_label(c))
            .collect();
        labels.join(", ")
    };
    let amount = match (filter.min_amount, filter.max_amount) {
        (None, None) => "Any".to_string(),
        (Some(min), None) => format!("{} or more", format_rp(min)),
        (None, Some(max)) => format!("{} or less", format_rp(max)),
        (Some(min), Some(max)) => format!("{} – {}", format_rp(min), format_rp(max)),
    };
    let name = match filter.query.trim() {
        "" => "Any".to_string(),
        query => format!("Contains \"{query}\""),
    };
    let kept = |skipped: bool| if skipped { "Left out" } else { "Included" }.to_string();
    let details = [
        ("Period", export.title.clone()),
        ("First and last entry", first_and_last),
        ("Categories", categories),
        ("Name", name),
        ("Amount", amount),
        ("Fixed bills", kept(filter.skip_fixed_bills)),
        ("Transfers and estimates", kept(filter.skip_uncounted)),
        ("Exported on", day(export.today)),
    ];
    let wrapped = value.set_text_wrap().set_align(FormatAlign::Top);
    let label = label.set_align(FormatAlign::Top);
    for (row, (name, text)) in (6u32..).zip(&details) {
        sheet.write_string_with_format(row, 0, *name, &label)?;
        sheet.write_string_with_format(row, 1, text, &wrapped)?;
    }
    Ok(())
}

fn entries_sheet(sheet: &mut Worksheet, entries: &[Entry]) -> Result<(), XlsxError> {
    let rupiah = Format::new().set_num_format(RUPIAH);
    let date = Format::new()
        .set_num_format(DATE)
        .set_align(FormatAlign::Left);
    sheet.set_name("Entries")?;
    for (row, e) in (1u32..).zip(entries) {
        match parse_date(&e.spent_on) {
            Some(d) => sheet.write_datetime_with_format(row, 0, excel_date(d)?, &date)?,
            None => sheet.write_string(row, 0, &e.spent_on)?,
        };
        sheet.write_string(row, 1, entry_name(e))?;
        sheet.write_string(row, 2, report_category_label(report_category(e)))?;
        sheet.write_number_with_format(row, 5, e.amount as f64, &rupiah)?;
        sheet.write_string(row, 3, entry_type(e))?;
        sheet.write_string(row, 4, if counts_in_report(e) { "Yes" } else { "No" })?;
    }
    let width = name_width(entries.iter().map(entry_name));
    finish_table(
        sheet,
        entries.len(),
        &[
            ("Date", 14.0, false),
            ("Name", width, false),
            ("Category", 18.0, false),
            ("Type", 14.0, false),
            ("Counted", 12.0, false),
            ("Amount", 18.0, true),
        ],
    )
}

/// Same wording as History.
fn entry_name(e: &Entry) -> &str {
    if e.is_estimate {
        "Estimated day"
    } else {
        &e.name
    }
}

fn entry_type(e: &Entry) -> &'static str {
    if e.is_estimate {
        "Estimate"
    } else if e.category_id.as_deref() == Some("transfer") {
        "Transfer"
    } else if is_fixed_bill(e) {
        "Fixed bill"
    } else {
        "Expense"
    }
}

fn category_sheet(
    sheet: &mut Worksheet,
    export: &Export,
    categories: &[CategoryTotal],
) -> Result<(), XlsxError> {
    let rupiah = Format::new().set_num_format(RUPIAH);
    let percent = Format::new().set_num_format("0.0%");
    let total = counted_total(export.entries).max(1) as f64;
    sheet.set_name("By category")?;
    for (row, cat) in (1u32..).zip(categories) {
        let count = export
            .entries
            .iter()
            .filter(|e| counts_in_report(e) && report_category(e) == cat.category_id)
            .count();
        sheet.write_string(row, 0, &cat.label)?;
        sheet.write_number(row, 1, count as f64)?;
        sheet.write_number_with_format(row, 2, cat.amount as f64, &rupiah)?;
        sheet.write_number_with_format(row, 3, cat.amount as f64 / total, &percent)?;
    }
    finish_table(
        sheet,
        categories.len(),
        &[
            ("Category", 20.0, false),
            ("Entries", 12.0, true),
            ("Spent", 18.0, true),
            ("Share", 12.0, true),
        ],
    )
}

/// Categories down, months across, with totals that follow later edits.
fn month_sheet(
    sheet: &mut Worksheet,
    export: &Export,
    categories: &[CategoryTotal],
) -> Result<(), XlsxError> {
    let rupiah = Format::new().set_num_format(RUPIAH);
    let bold = Format::new().set_bold();
    let bold_rupiah = rupiah.clone().set_bold();
    let mut cells: HashMap<(&str, NaiveDate), i64> = HashMap::new();
    let mut months = BTreeSet::new();
    for e in export.entries.iter().filter(|e| counts_in_report(e)) {
        if let Some(month) = parse_date(&e.spent_on).and_then(|d| export.months.get(&d)) {
            *cells.entry((report_category(e), *month)).or_insert(0) += e.amount;
            months.insert(*month);
        }
    }
    let total_col = months.len() as u16 + 1;
    let total_row = categories.len() as u32 + 1;

    sheet.set_name("By month")?;
    sheet.set_column_width(0, 20)?;
    sheet.set_column_range_width(1, total_col, 16)?;
    sheet.set_row_height(0, 24)?;
    sheet.write_string_with_format(0, 0, "Category", &header(false))?;
    for (col, month) in (1u16..).zip(&months) {
        let name = month.format("%b %Y").to_string();
        sheet.write_string_with_format(0, col, name, &header(true))?;
    }
    sheet.write_string_with_format(0, total_col, "Total", &header(true))?;

    let sum = |r1, c1, r2, c2, result: i64| {
        let range = rust_xlsxwriter::utility::cell_range(r1, c1, r2, c2);
        Formula::new(format!("=SUM({range})")).set_result(result.to_string())
    };
    for (row, cat) in (1u32..).zip(categories) {
        sheet.write_string(row, 0, &cat.label)?;
        for (col, month) in (1u16..).zip(&months) {
            let spent = cells.get(&(cat.category_id.as_str(), *month));
            sheet.write_number_with_format(row, col, *spent.unwrap_or(&0) as f64, &rupiah)?;
        }
        if months.is_empty() {
            sheet.write_number_with_format(row, total_col, 0.0, &bold_rupiah)?;
        } else {
            let formula = sum(row, 1, row, total_col - 1, cat.amount);
            sheet.write_formula_with_format(row, total_col, formula, &bold_rupiah)?;
        }
    }
    if !categories.is_empty() {
        sheet.write_string_with_format(total_row, 0, "Total", &bold)?;
        for (col, month) in (1u16..).zip(&months) {
            let spent = cells
                .iter()
                .filter(|((_, m), _)| m == month)
                .map(|(_, amount)| amount)
                .sum();
            let formula = sum(1, col, total_row - 1, col, spent);
            sheet.write_formula_with_format(total_row, col, formula, &bold_rupiah)?;
        }
        let total = counted_total(export.entries);
        if months.is_empty() {
            sheet.write_number_with_format(total_row, total_col, 0.0, &bold_rupiah)?;
        } else {
            let formula = sum(1, total_col, total_row - 1, total_col, total);
            sheet.write_formula_with_format(total_row, total_col, formula, &bold_rupiah)?;
        }
    }
    sheet.set_freeze_panes(1, 1)?;
    sheet.set_repeat_rows(0, 0)?;
    sheet.set_landscape();
    sheet.set_print_fit_to_pages(1, 0);
    Ok(())
}

fn name_sheet(sheet: &mut Worksheet, names: &[HistoryNameGroup]) -> Result<(), XlsxError> {
    let rupiah = Format::new().set_num_format(RUPIAH);
    sheet.set_name("By name")?;
    for (row, group) in (1u32..).zip(names) {
        sheet.write_string(row, 0, &group.name)?;
        sheet.write_number(row, 1, f64::from(group.count))?;
        sheet.write_number_with_format(row, 2, group.total as f64, &rupiah)?;
        let average = group.total as f64 / f64::from(group.count.max(1));
        sheet.write_number_with_format(row, 3, average, &rupiah)?;
    }
    let width = name_width(names.iter().map(|g| g.name.as_str()));
    finish_table(
        sheet,
        names.len(),
        &[
            ("Name", width, false),
            ("Times", 12.0, true),
            ("Spent", 18.0, true),
            ("Average", 18.0, true),
        ],
    )
}
