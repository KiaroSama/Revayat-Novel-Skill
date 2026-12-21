use crate::{Agent, InstallError, IoContext, Scope, files, lock, transaction};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_STATUS_RECEIPTS: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Absent,
    Unknown,
    Unstable,
    Prepared,
    CleanupPending,
    Committed,
    Conflict,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct StatusReport {
    pub schema: &'static str,
    pub status: Status,
    pub installed: usize,
    pub receipts: usize,
    pub backups: usize,
    pub participants: usize,
    pub phase: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<&'static str>,
}

impl StatusReport {
    fn new(status: Status) -> Self {
        Self {
            schema: "revayat-novel/install-status@1",
            status,
            installed: 0,
            receipts: 0,
            backups: 0,
            participants: 0,
            phase: None,
            cause: None,
        }
    }
}

#[derive(PartialEq, Eq)]
struct Observation {
    report: StatusReport,
    selected: Vec<Receipt>,
}

#[derive(PartialEq, Eq)]
struct Receipt {
    path: PathBuf,
    time: SystemTime,
    record: transaction::Record,
}

fn latest_receipt<'a>(
    receipts: &'a [Receipt],
    destination: &str,
) -> Result<Option<(usize, &'a transaction::Participant)>, InstallError> {
    let mut matches = receipts.iter().enumerate().filter_map(|(index, receipt)| {
        if receipt.record.phase != transaction::Phase::Committed {
            return None;
        }
        receipt
            .record
            .participants
            .iter()
            .find(|participant| participant.destination == destination)
            .map(|participant| (index, participant))
    });
    let Some((index, participant)) = matches.next() else {
        return Ok(None);
    };
    if matches
        .next()
        .is_some_and(|(other, _)| receipts[index].time == receipts[other].time)
    {
        return Err(InstallError::InvalidState(receipts[index].path.clone()));
    }
    Ok(Some((index, participant)))
}

fn observe(base: &Path, agent: Agent, scope: Scope) -> Result<Observation, InstallError> {
    let mut report = StatusReport::new(Status::Absent);
    let destinations = agent
        .destinations(scope)
        .map(|path| files::relative(&path))
        .collect::<Result<Vec<_>, _>>()?;
    let mut installed = BTreeSet::new();
    for relative in &destinations {
        let path = base.join(relative);
        files::admit(&path)?;
        match files::kind(&path)? {
            Some(m) if m.is_dir() => {
                installed.insert(relative.as_str());
            }
            Some(_) => return Err(InstallError::InvalidState(path)),
            None => {}
        }
    }
    report.installed = installed.len();
    let Some(state) = lock::state(base)? else {
        if report.installed != 0 {
            report.status = Status::Unknown;
        }
        return Ok(Observation {
            report,
            selected: Vec::new(),
        });
    };
    let mut receipts = Vec::new();
    let journal = state.join("journal.json");
    let mut has_journal = None;
    for entry in fs::read_dir(&state).at("Read installer status", &state)? {
        let entry = entry.at("Read installer status member", &state)?;
        let path = entry.path();
        let Some(m) = files::kind(&path)? else {
            return Err(InstallError::Conflict(path));
        };
        if path == journal {
            if !m.is_file() {
                return Err(InstallError::InvalidState(path));
            }
            has_journal = Some((
                m.modified().at("Read journal timestamp", &path)?,
                path.clone(),
            ));
        }
        if entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.starts_with("receipt-") && s.ends_with(".json"))
        {
            if !m.is_file() {
                return Err(InstallError::InvalidState(path));
            }
            if receipts.len() == MAX_STATUS_RECEIPTS {
                report.status = Status::Unknown;
                report.cause = Some("receipt-history-capacity");
                report.receipts = MAX_STATUS_RECEIPTS + 1;
                return Ok(Observation {
                    report,
                    selected: Vec::new(),
                });
            }
            receipts.push((m.modified().at("Read receipt timestamp", &path)?, path));
        }
    }
    report.receipts = receipts.len();
    report.backups = transaction::backup_count(&state)?;
    use transaction::Phase;
    if let Some((time, path)) = has_journal {
        let record = transaction::read_record(base, &path)?;
        report.participants = record.participants.len();
        report.phase = Some(match record.phase {
            Phase::Prepared => "prepared",
            Phase::Committed => "committed",
            Phase::RolledBack => "rolled_back",
        });
        report.status = match transaction::consistent(base, &record) {
            Ok(()) if record.phase == Phase::Committed => Status::CleanupPending,
            Ok(()) => Status::Prepared,
            Err(InstallError::Conflict(_)) => Status::Conflict,
            Err(error) => return Err(error),
        };
        return Ok(Observation {
            report,
            selected: vec![Receipt { path, time, record }],
        });
    }

    receipts.sort_unstable();
    let receipts = receipts
        .into_iter()
        .rev()
        .map(|(time, path)| {
            let record = transaction::read_record(base, &path)?;
            Ok(Receipt { path, time, record })
        })
        .collect::<Result<Vec<_>, InstallError>>()?;
    let mut claims = Vec::new();
    let mut incomplete = false;
    for destination in &destinations {
        if let Some(claim) = latest_receipt(&receipts, destination)? {
            claims.push(claim);
        } else if installed.contains(destination.as_str()) {
            incomplete = true;
        }
    }
    let pointer = "AGENTS.md";
    if claims.iter().any(|(index, _)| {
        receipts[*index]
            .record
            .participants
            .iter()
            .any(|participant| participant.destination == pointer)
    }) && let Some(claim) = latest_receipt(&receipts, pointer)?
    {
        claims.push(claim);
    }
    report.participants = claims.len();
    report.status = if incomplete {
        Status::Unknown
    } else {
        Status::Absent
    };
    if !claims.is_empty() {
        report.phase = Some("committed");
        if !incomplete {
            report.status = Status::Committed;
        }
    }
    let mut selected = BTreeSet::new();
    for (index, participant) in claims {
        selected.insert(index);
        match transaction::consistent_participant(base, participant, Phase::Committed) {
            Ok(()) => {}
            Err(InstallError::Conflict(_)) => report.status = Status::Conflict,
            Err(error) => return Err(error),
        }
    }
    if selected.is_empty()
        && let Some((index, receipt)) = receipts.iter().enumerate().find(|(_, receipt)| {
            receipt
                .record
                .participants
                .iter()
                .any(|participant| destinations.contains(&participant.destination))
        })
    {
        selected.insert(index);
        let pointer_current = matches!(agent, Agent::Opencode | Agent::Antigravity | Agent::All)
            && !receipts[..index].iter().any(|newer| {
                newer.record.phase == Phase::Committed
                    && newer
                        .record
                        .participants
                        .iter()
                        .any(|p| p.destination == pointer)
            });
        let participants = receipt
            .record
            .participants
            .iter()
            .filter(|p| {
                destinations.contains(&p.destination)
                    || (pointer_current && p.destination == pointer)
            })
            .collect::<Vec<_>>();
        report.participants = participants.len();
        report.phase = Some(match receipt.record.phase {
            Phase::Prepared => "prepared",
            Phase::RolledBack => "rolled_back",
            Phase::Committed => "committed",
        });
        match participants
            .iter()
            .try_for_each(|p| transaction::consistent_participant(base, p, receipt.record.phase))
        {
            Ok(()) if receipt.record.phase == Phase::RolledBack && installed.is_empty() => {}
            Ok(()) => report.status = Status::Unknown,
            Err(InstallError::Conflict(_)) => report.status = Status::Conflict,
            Err(error) => return Err(error),
        }
    }
    let selected = receipts
        .into_iter()
        .enumerate()
        .filter_map(|(index, receipt)| selected.contains(&index).then_some(receipt))
        .collect();
    Ok(Observation { report, selected })
}

pub fn inspect(base: &Path, agent: Agent, scope: Scope) -> StatusReport {
    let query = || files::root(base).and_then(|base| observe(&base, agent, scope));
    match (query(), query()) {
        (Ok(first), Ok(second)) if first == second => second.report,
        (Ok(_), _) | (_, Ok(_)) => {
            let mut report = StatusReport::new(Status::Unstable);
            report.cause = Some("state-changed");
            report
        }
        (Err(_), Err(_)) => {
            let mut report = StatusReport::new(Status::Unknown);
            report.cause = Some("unverifiable-state");
            report
        }
    }
}
