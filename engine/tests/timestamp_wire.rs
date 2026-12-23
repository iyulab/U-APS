//! The strings a due date is read from and written as. A request or a saved
//! result crosses versions, so these are a contract.

use uaps_engine::Job;

fn job_json(due: &str) -> String {
    let mut job = serde_json::to_value(Job::new("J")).expect("a job serializes");
    job["due_date"] = due.into();
    job.to_string()
}

fn read(due: &str) -> Result<Job, serde_json::Error> {
    serde_json::from_str(&job_json(due))
}

fn written(due: &str) -> String {
    let job = read(due).unwrap_or_else(|e| panic!("{due}: {e}"));
    let json = serde_json::to_value(job).expect("a job serializes");
    json["due_date"].as_str().expect("a string").to_string()
}

#[test]
fn a_date_is_written_in_utc_with_milliseconds_only_when_there_are_any() {
    for (sent, back) in [
        ("1970-01-01T00:00:00Z", "1970-01-01T00:00:00Z"),
        ("2024-01-22T16:00:00Z", "2024-01-22T16:00:00Z"),
        ("2024-01-22T16:00:00.250Z", "2024-01-22T16:00:00.250Z"),
        ("2024-01-22T16:00:00.5Z", "2024-01-22T16:00:00.500Z"),
        ("2024-01-22T16:00:00+09:00", "2024-01-22T07:00:00Z"),
        ("2024-01-01T00:30:00-05:30", "2024-01-01T06:00:00Z"),
        ("2024-01-01T00:30:00+09:00", "2023-12-31T15:30:00Z"),
        // What System.Text.Json writes for a DateTimeOffset.
        (
            "2024-01-22T16:00:00.2500000+00:00",
            "2024-01-22T16:00:00.250Z",
        ),
        ("2024-02-29T23:59:59.999Z", "2024-02-29T23:59:59.999Z"),
        ("1969-12-31T23:59:59.999Z", "1969-12-31T23:59:59.999Z"),
        ("0001-01-01T00:00:00Z", "0001-01-01T00:00:00Z"),
        ("9999-12-31T23:59:59Z", "9999-12-31T23:59:59Z"),
        ("2024-01-22t16:00:00z", "2024-01-22T16:00:00Z"),
        ("2024-01-22 16:00:00Z", "2024-01-22T16:00:00Z"),
    ] {
        assert_eq!(written(sent), back, "{sent}");
    }
}

#[test]
fn a_date_that_is_not_one_is_refused() {
    for sent in [
        "",
        "2024-01-22",
        "2024-01-22T16:00:00",
        "2023-02-29T00:00:00Z",
        "2024-13-01T00:00:00Z",
        "2024-00-01T00:00:00Z",
        "2024-04-31T00:00:00Z",
        "2024-01-22T24:00:00Z",
        "2024-01-22T16:60:00Z",
        "2024-01-22T16:00:61Z",
        "2024-01-22T16:00:00.Z",
        "2024-01-22T16:00:00+24:00",
        "2024-01-22T16:00:00Zx",
        "tomorrow",
    ] {
        assert!(read(sent).is_err(), "{sent:?} was read");
    }
}
