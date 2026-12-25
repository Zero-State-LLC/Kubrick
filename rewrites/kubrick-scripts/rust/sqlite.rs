// Minimal libsqlite3 bindings. The telemetry port links -lsqlite3 and does not
// require the sqlite3 command.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};

extern "C" {
    fn sqlite3_open(filename: *const c_char, db: *mut *mut c_void) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        callback: Option<unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int>,
        arg: *mut c_void,
        errmsg: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_free(ptr: *mut c_void);
}

struct Collect {
    rows: Vec<Vec<String>>,
}

unsafe extern "C" fn collect_row(arg: *mut c_void, count: c_int, values: *mut *mut c_char, _names: *mut *mut c_char) -> c_int {
    let state = &mut *(arg as *mut Collect);
    let mut row = Vec::new();
    for i in 0..count {
        let ptr = *values.add(i as usize);
        if ptr.is_null() {
            row.push(String::new());
        } else {
            row.push(CStr::from_ptr(ptr).to_string_lossy().into_owned());
        }
    }
    state.rows.push(row);
    0
}

fn sqlite_query(db_path: &Path, sql: &str) -> Result<Vec<Vec<String>>, String> {
    let path = CString::new(db_path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let sql = CString::new(sql).map_err(|e| e.to_string())?;
    unsafe {
        let mut db: *mut c_void = std::ptr::null_mut();
        if sqlite3_open(path.as_ptr(), &mut db) != 0 {
            if !db.is_null() {
                sqlite3_close(db);
            }
            return Err("STATE_UNAVAILABLE".into());
        }
        let mut collect = Collect { rows: Vec::new() };
        let mut errmsg: *mut c_char = std::ptr::null_mut();
        let rc = sqlite3_exec(
            db,
            sql.as_ptr(),
            Some(collect_row),
            &mut collect as *mut Collect as *mut c_void,
            &mut errmsg,
        );
        if !errmsg.is_null() {
            sqlite3_free(errmsg as *mut c_void);
        }
        sqlite3_close(db);
        if rc != 0 {
            return Err("STATE_UNAVAILABLE".into());
        }
        Ok(collect.rows)
    }
}
