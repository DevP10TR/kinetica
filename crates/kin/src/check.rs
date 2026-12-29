//! Name resolution and type checking. Each function is checked alone against the
//! signatures in `Env`, which is what lets Live recheck only what changed.

use crate::ast::*;
use crate::diag::{Diag, Edit, Pos};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct TE {
    pub k: TK,
    pub ty: Ty,
    pub pos: Pos,
}

#[derive(Clone, Debug)]
pub enum TK {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    None,
    Some(Box<TE>),
    Local(usize),
    /// A constant that is built at its first use.
    Const(String, Box<TE>),
    List(Vec<TE>),
    Fill(Box<TE>, Box<TE>),
    Struct(Vec<TE>),
    /// Number of the case, its values, and the most values that a case of the enum has.
    Variant(usize, Vec<TE>, usize),
    FnRef(String),
    /// A function without a name, with the values it needs from around it.
    Closure(String, Vec<TE>),
    /// One of these values, in the function; -1 is the function itself.
    Captured(i64),
    /// `x?`, until `lift` replaces it.
    Try(Box<TE>),
    CallPtr(Box<TE>, Vec<TE>),
    /// `sort`, `map` or `filter`: the list, the local that gets each element, and what is computed from it.
    Each(&'static str, Box<TE>, usize, Box<TE>),
    /// Keys and values in turn.
    Map(Vec<TE>),
    /// A function and its arguments; the first is the list it runs over.
    Parallel(String, Vec<TE>),
    Bin(Op, Box<TE>, Box<TE>),
    /// `c ? a : b`
    Pick(Box<TE>, Box<TE>, Box<TE>),
    Neg(Box<TE>),
    Not(Box<TE>),
    Call(String, Vec<TE>),
    /// An argument the callee may change.
    MutArg(Box<TE>),
    /// A runtime function, by symbol name.
    Rt(&'static str, Vec<TE>),
    /// A built-in that the code generator expands itself.
    Inline(&'static str, Vec<TE>),
    /// A built-in that changes its first argument in place.
    ListOp(&'static str, Vec<TE>),
    Index(Box<TE>, Box<TE>),
    Field(Box<TE>, usize),
    ToStr(Box<TE>, Option<u8>, bool),
    Concat(Vec<TE>),
}

#[derive(Clone, Debug)]
pub enum TS {
    Set(TE, Option<Op>, TE),
    If(TE, Vec<TS>, Vec<TS>),
    IfLet(usize, TE, Vec<TS>, Vec<TS>),
    While(TE, Vec<TS>),
    ForRange(usize, TE, TE, bool, Vec<TS>),
    ForList(usize, TE, Vec<TS>),
    ForMap(usize, Option<usize>, TE, Vec<TS>),
    Return(Option<TE>, Pos),
    Break,
    Continue,
    Expr(TE),
    /// Locals of a block that end here.
    Drop(Vec<usize>),
}

#[derive(Clone, Debug)]
pub struct Local {
    pub name: String,
    pub ty: Ty,
    pub is_mut_param: bool,
}

#[derive(Clone, Debug)]
pub struct TFunc {
    pub name: String,
    pub locals: Vec<Local>,
    pub nparams: usize,
    pub ret: Ty,
    pub body: Vec<TS>,
    /// Functions without a name that were written inside of it.
    pub inner: Vec<TFunc>,
    /// Functions for any type that it calls, with the types.
    pub needs: Vec<Need>,
}

/// A function for any type, for certain types.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    /// As in `first<int>`.
    pub name: String,
    pub of: String,
    pub types: Vec<(String, Ty)>,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sig {
    pub params: Vec<(String, Ty, bool)>,
    pub ret: Ty,
}

#[derive(Clone, Debug, Default)]
pub struct Env {
    pub structs: HashMap<String, Vec<(String, Ty)>>,
    /// Enums: cases with their fields.
    pub enums: HashMap<String, Vec<(String, Vec<(String, Ty)>)>>,
    pub fns: HashMap<String, Sig>,
    /// Functions with a letter for a type, like `to first(xs: [T]) -> T?`.
    pub any: HashMap<String, Func>,
    /// What the letters are at the moment.
    pub letters: std::cell::RefCell<HashMap<String, Ty>>,
    /// Values for parameters and fields that are left out.
    pub defaults: HashMap<String, Vec<Option<Expr>>>,
    pub consts: HashMap<String, (EK, Ty)>,
    /// Constants that are lists, maps or structs. They are built once.
    pub built: HashMap<String, TE>,
    /// Names of imported files.
    pub modules: HashSet<String>,
}

/// Structs that exist in every program.
pub const PRELUDE: &str = "thing DirEntry\n    name: text\n    is_dir: flag\n    size: int\nthing WebReply\n    status: int\n    text: text\nthing Solid\n    id: int\n";

/// name, parameters, result, runtime symbol. `!` appends the source position,
/// for functions that can stop the program.
pub const BUILTINS: &[(&str, &str, &str, &str)] = &[
    ("ask", "text", "text", "input!"),
    ("parse_int", "text", "int?", "parse_i64"),
    ("parse_num", "text", "num?", "parse_f64"),
    ("random", "int,int", "int", "random!"),
    ("clock", "", "num", "clock"),
    ("sleep", "int", "", "sleep"),
    ("args", "", "[text]", "args"),
    ("program_path", "", "text", "program_path"),
    ("exit", "int", "", "exit"),
    ("read_file", "text", "text?", "read_file"),
    ("write_file", "text,text", "flag", "write_file"),
    ("append_file", "text,text", "flag", "append_file"),
    ("list_dir", "text", "[DirEntry]?", "list_dir"),
    ("make_dir", "text", "flag", "make_dir"),
    ("rename_file", "text,text", "flag", "rename_file"),
    ("delete_file", "text", "flag", "delete_file"),
    ("file_exists", "text", "flag", "file_exists"),
    ("current_dir", "", "text", "current_dir"),
    ("join_path", "text,text", "text", "join_path"),
    ("parent_dir", "text", "text", "parent_dir"),
    ("shell.grid", "text", "", "screen_open"),
    ("kui.width", "", "int", "screen_width"),
    ("kui.height", "", "int", "screen_height"),
    // Both have these: the ordinary terminal and apps.
    ("shell.show", "", "flag", "app_show"),
    ("shell.close", "", "", "screen_close"),
    ("shell.width", "", "int", "screen_width"),
    ("shell.height", "", "int", "screen_height"),
    ("shell.ease", "text,num,int", "num", "screen_ease"),
    ("shell.spinner", "", "text", "screen_spinner"),
    ("shell.clicked", "", "flag", "screen_clicked"),
    ("shell.mouse_x", "", "int", "screen_mouse_x"),
    ("shell.mouse_y", "", "int", "screen_mouse_y"),
    ("shell.color", "text,text", "text", "shell_color"),
    ("shell.clear", "", "", "shell_clear"),
    ("shell.table", "[text],[[text]]", "", "shell_table"),
    ("shell.progress", "text,num", "", "shell_progress"),
    ("shell.choose", "text,[text]", "int", "shell_choose"),
    ("shell.next_key", "", "text", "screen_key"),
    ("shell.put", "int,int,text,text", "", "screen_text"),
    ("shell.fill", "int,int,int,int,text", "", "screen_fill"),
    ("shell.frame", "text,int,int,int,int,flag", "", "screen_window"),
    ("shell.cells", "text,int,int,int,int,[text],[[text]],int", "", "screen_table"),
    ("shell.bar", "int,int,int,num", "", "screen_progress"),
    ("shell.edit", "text,text", "text", "screen_edit"),
    ("kui.ease", "text,num,int", "num", "screen_ease"),
    // What `animate x to y over ms` stands for.
    ("kui.move", "num,num,int", "num", "screen_move"),
    ("kui.spinner", "", "text", "screen_spinner"),
    ("kui.clicked", "", "flag", "screen_clicked"),
    ("kui.mouse_x", "", "int", "screen_mouse_x"),
    ("kui.mouse_y", "", "int", "screen_mouse_y"),
    ("shell.paint", "int,int,int,int", "", "screen_picture"),
    ("shell.icon", "int,int,int,text,[text],text", "", "screen_icon"),
    ("chr", "int", "text", "chr"),
    ("ord", "text", "int", "ord"),
    ("db.open", "text", "int?", "db_open"),
    ("db.close", "int", "", "db_close"),
    ("db.run", "int,text,[text]", "flag", "db_run"),
    ("db.rows", "int,text,[text]", "[[text]]?", "db_rows"),
    ("db.value", "int,text,[text]", "text?", "db_value"),
    ("db.json", "int,text,[text]", "text", "db_json"),
    ("db.columns", "int,text", "[text]", "db_columns"),
    ("db.last_id", "int", "int", "db_last_id"),
    ("db.changes", "int", "int", "db_changes"),
    ("hash.text", "text,text", "text", "hash_text!"),
    ("hash.file", "text,text", "text?", "hash_file!"),
    ("hash.sign", "text,text", "text", "hash_sign"),
    ("hash.secret", "int", "text", "hash_secret"),
    ("base64", "[int]", "text", "to_base64"),
    ("from_base64", "text", "[int]?", "from_base64"),
    ("from_url", "text", "text", "from_url"),
    ("net.open", "text,int", "int?", "net_open"),
    ("net.listen", "int", "int?", "net_listen"),
    ("net.accept", "int", "int?", "net_accept"),
    ("net.send", "int,text", "flag", "net_send"),
    ("net.line", "int", "text?", "net_line"),
    ("net.close", "int", "", "net_close"),
    ("num_bits", "num", "uint", "num_bits"),
    ("bits_num", "uint", "num", "bits_num"),
    ("bytes_text", "[int]", "text?", "bytes_text"),
    ("sin", "num", "num", "sin"),
    ("cos", "num", "num", "cos"),
    ("tan", "num", "num", "tan"),
    ("atan2", "num,num", "num", "atan2"),
    ("exp", "num", "num", "exp"),
    ("log", "num", "num", "log"),
    ("round", "num", "num", "round"),
    ("ceil", "num", "num", "ceil"),
    ("draw.open", "text,num,num", "", "window_open"),
    ("draw.open_bare", "text,num,num", "", "window_open_bare"),
    ("draw.drag_area", "num,num,num,num", "", "window_drag_area"),
    ("draw.minimize", "", "", "window_minimize"),
    ("draw.maximize", "", "", "window_maximize"),
    ("draw.maximized", "", "flag", "window_maximized"),
    ("draw.right_clicked", "", "flag", "window_right_clicked"),
    ("draw.pointer", "text", "", "window_pointer"),
    ("draw.show", "", "flag", "window_show"),
    ("draw.quit", "", "", "window_close"),
    ("draw.title", "text", "", "window_title"),
    ("draw.width", "", "num", "window_width"),
    ("draw.height", "", "num", "window_height"),
    ("draw.key", "", "text", "window_key"),
    ("draw.held", "text", "flag", "window_held"),
    ("draw.mouse_x", "", "num", "window_mouse_x"),
    ("draw.mouse_y", "", "num", "window_mouse_y"),
    ("draw.clicked", "", "flag", "window_clicked"),
    ("draw.pressed", "", "flag", "window_pressed"),
    ("draw.wheel", "", "num", "window_wheel"),
    ("draw.focused", "", "flag", "window_focused"),
    ("clipboard.get", "", "text", "clipboard_get"),
    ("clipboard.set", "text", "flag", "clipboard_set"),
    ("draw.canvas", "num,num,num", "", "draw_canvas"),
    ("draw.clear", "text", "", "draw_clear"),
    ("draw.rect", "num,num,num,num,text", "", "draw_rect"),
    ("draw.round", "num,num,num,num,num,text", "", "draw_round"),
    ("draw.circle", "num,num,num,text", "", "draw_circle"),
    ("draw.line", "num,num,num,num,num,text", "", "draw_line"),
    ("draw.picture", "num,num,num,num,text", "flag", "draw_picture"),
    ("draw.icon", "num,num,num,text,[text]", "", "draw_icon"),
    ("draw.path", "text", "", "draw_path"),
    ("draw.start", "num,num", "", "draw_start"),
    ("draw.to", "num,num", "", "draw_to"),
    ("draw.curve", "num,num,num,num,num,num", "", "draw_curve"),
    ("draw.close", "", "", "draw_close"),
    ("draw.fill", "text", "", "draw_fill"),
    ("draw.stroke", "num,text", "", "draw_stroke"),
    ("draw.text", "num,num,text,num,text", "", "draw_text"),
    ("draw.text_width", "text,num,text", "num", "draw_text_width"),
    ("draw.font", "text", "flag", "draw_font"),
    ("draw.snap", "num", "num", "draw_snap"),
    ("draw.text_height", "num,text", "num", "draw_text_height"),
    ("draw.push", "", "", "draw_push"),
    ("draw.pop", "", "", "draw_pop"),
    ("draw.shift", "num,num", "", "draw_shift"),
    ("draw.turn", "num", "", "draw_turn"),
    ("draw.scale", "num", "", "draw_scale"),
    ("draw.save", "text", "flag", "draw_save"),
    ("draw.look", "int", "text", "draw_look"),
    ("kui.open", "text,num,num", "", "app_open"),
    ("kui.terminal", "text", "", "app_terminal"),
    ("kui.show", "", "flag", "app_show"),
    ("kui.chart", "[num],num", "", "app_chart"),
    ("kui.tree", "text,[text],int,num", "int", "app_tree"),
    ("kui.close", "", "", "app_close"),
    ("kui.theme", "text", "", "app_theme"),
    ("kui.accent", "text", "", "app_accent"),
    ("kui.title", "text", "", "app_title"),
    ("kui.text", "text", "", "app_text"),
    ("kui.space", "num", "", "app_space"),
    ("kui.line", "", "", "app_line"),
    ("kui.button", "text", "flag", "app_button"),
    ("kui.link", "text", "flag", "app_link"),
    ("kui.input", "text,text", "text", "app_input"),
    ("kui.area", "text,text,int", "text", "app_area"),
    ("kui.check", "text,flag", "flag", "app_check"),
    ("kui.toggle", "text,flag", "flag", "app_toggle"),
    ("kui.slider", "text,num,num,num", "num", "app_slider"),
    ("kui.choose", "text,[text],int", "int", "app_choose"),
    ("kui.tabs", "[text],int", "int", "app_tabs"),
    ("kui.list", "text,[text],int,num", "int", "app_list"),
    ("kui.table", "text,[text],[[text]],int,num", "int", "app_table"),
    ("kui.progress", "num", "", "app_progress"),
    ("kui.message", "text", "", "app_message"),
    ("kui.row", "", "", "app_row"),
    ("kui.card", "", "", "app_card"),
    ("kui.box", "text", "", "app_box!"),
    ("kui.style", "text,text", "", "app_style!"),
    ("kui.bubble", "text,text", "", "app_bubble"),
    ("kui.markdown", "text", "", "app_markdown"),
    ("kui.steps", "text,text,[text],flag", "flag", "app_steps"),
    ("kui.prompt", "text,text", "text", "app_prompt"),
    ("kui.sent", "", "flag", "app_sent"),
    ("kui.status", "text,text", "", "app_status"),
    ("kui.picture", "text,num", "flag", "app_picture"),
    ("kui.side", "num", "", "app_side"),
    ("kui.end", "", "", "app_end"),
    ("kui.window", "text,num,num", "", "app_window"),
    ("kui.columns", "text,[num]", "", "app_columns!"),
    ("kui.stack", "text,[num]", "", "app_stack!"),
    ("kui.pane", "text", "", "app_pane!"),
    ("kui.menu", "text,[text]", "int", "app_menu!"),
    ("kui.commands", "[text]", "int", "app_commands!"),
    ("kui.context", "text,[text]", "int", "app_context!"),
    ("kui.tip", "text", "", "app_tip!"),
    ("kui.key", "text", "flag", "app_key!"),
    ("kui.focus", "text", "", "app_focus!"),
    ("kui.pop", "text", "", "app_pop!"),
    ("kui.palette", "text,text,[text]", "int", "app_palette!"),
    ("kui.results", "text,text,[text]", "int", "app_results!"),
    ("kui.typed", "text", "text", "app_typed!"),
    ("kui.confirm", "text,text,[text]", "int", "app_confirm!"),
    ("kui.question", "text,text,text", "text?", "app_question!"),
    ("kui.files", "[text],int", "int", "app_files!"),
    ("kui.closed", "", "int", "app_closed!"),
    ("kui.quit", "", "flag", "app_quit!"),
    ("kui.code", "text,text,text,num", "text", "app_code!"),
    ("kui.mark", "text,int,text", "", "app_mark!"),
    ("kui.suggest", "text,[text]", "", "app_suggest!"),
    ("kui.word", "text", "text", "app_word!"),
    ("kui.picked", "text", "text", "app_picked!"),
    ("kui.insert", "text,text", "", "app_insert!"),
    ("kui.line_at", "text", "int", "app_line_at!"),
    ("kui.gutter", "text", "int", "app_gutter!"),
    ("kui.column_at", "text", "int", "app_column_at!"),
    ("kui.go", "text,int,int", "", "app_go!"),
    ("kui.changes", "text,text,text,text,num", "", "app_changes!"),
    ("kui.shell", "text,text,num", "flag", "app_shell!"),
    ("kui.stop", "text", "", "app_stop!"),
    ("kui.ready", "text", "flag", "app_ready!"),
    ("kui.send", "text,text", "", "app_send!"),
    ("world.open", "text", "", "scene_open"),
    ("world.sky", "text", "", "scene_sky"),
    ("world.view", "num,num,num", "", "scene_view"),
    ("world.watch", "Solid", "", "scene_watch"),
    ("world.add", "text,num,num,num", "Solid", "scene_add!"),
    ("world.show", "", "flag", "scene_show"),
    ("world.play", "", "", "scene_play"),
    // What a solid can do: `ball.jump(2, 900)`.
    ("Solid.at", "num,num,num", "", "scene_solid_at"),
    ("Solid.go", "num,num,num,int", "", "scene_solid_go"),
    ("Solid.moving", "", "flag", "scene_solid_moving"),
    ("Solid.turn", "num,num,num", "", "scene_solid_turn"),
    ("Solid.spin", "num", "", "scene_solid_spin"),
    ("Solid.jump", "num,int", "", "scene_solid_jump"),
    ("Solid.follow", "Solid,num", "", "scene_solid_follow"),
    ("Solid.join", "Solid", "", "scene_solid_join"),
    ("Solid.size", "num", "", "scene_solid_size"),
    ("Solid.color", "text", "", "scene_solid_color"),
    ("Solid.remove", "", "", "scene_solid_remove"),
    ("Solid.over", "", "flag", "scene_solid_over"),
    ("Solid.clicked", "", "flag", "scene_solid_clicked"),
    ("Solid.hits", "Solid", "flag", "scene_solid_hits"),
    ("Solid.x", "", "num", "scene_solid_x"),
    ("Solid.y", "", "num", "scene_solid_y"),
    ("Solid.z", "", "num", "scene_solid_z"),
    ("world.start", "text", "", "scene_start"),
    ("world.camera", "num,num,num,num,num,num", "", "scene_camera"),
    ("world.zoom", "num", "", "scene_zoom"),
    ("world.light", "num,num,num,num", "", "scene_light"),
    ("world.glow", "num", "", "scene_glow"),
    ("world.lamp", "num,num,num,num,text", "", "scene_lamp"),
    ("world.box", "num,num,num,text", "", "scene_box"),
    ("world.ball", "num,text", "", "scene_ball"),
    ("world.tube", "num,num,text", "", "scene_tube"),
    ("world.cone", "num,num,text", "", "scene_cone"),
    ("world.ring", "num,num,text", "", "scene_ring"),
    ("world.floor", "num,text,text", "", "scene_floor"),
    ("world.triangle", "num,num,num,num,num,num,num,num,num,text", "", "scene_triangle"),
    ("world.mesh", "[num],[int],text", "", "scene_mesh"),
    ("world.line", "num,num,num,num,num,num,num,text", "", "scene_line"),
    ("world.push", "", "", "scene_push"),
    ("world.pop", "", "", "scene_pop"),
    ("world.shift", "num,num,num", "", "scene_shift"),
    ("world.turn_x", "num", "", "scene_turn_x"),
    ("world.turn_y", "num", "", "scene_turn_y"),
    ("world.turn_z", "num", "", "scene_turn_z"),
    ("world.scale", "num", "", "scene_scale"),
    ("world.shine", "num", "", "scene_shine"),
    ("world.smooth", "flag", "", "scene_smooth"),
    ("world.see", "num", "", "scene_see"),
    ("world.shadow", "flag", "", "scene_shadow"),
    ("world.draw", "", "", "scene_draw"),
    ("world.pick", "num,num", "int", "scene_pick"),
    ("world.name", "int", "", "scene_name"),
    ("world.save", "text", "flag", "scene_save"),
    ("world.load", "text", "int", "scene_load"),
    ("world.model", "int,text", "", "scene_model"),
    ("bg.run", "text", "int", "bg_run"),
    ("bg.ask", "text,text,[text],text", "int", "bg_ask"),
    ("bg.find", "text,text", "int", "bg_find"),
    ("bg.read", "int", "text", "bg_read"),
    ("bg.running", "int", "flag", "bg_running"),
    ("bg.code", "int", "int", "bg_code"),
    ("bg.stop", "int", "", "bg_stop"),
    ("cli.about", "text", "", "cli_about"),
    ("cli.option", "text,text,text", "text", "cli_option"),
    ("cli.on", "text,text", "flag", "cli_on"),
    ("cli.rest", "", "[text]", "cli_rest"),
    ("diff", "text,text", "[text]", "diff"),
    ("delete_folder", "text", "flag", "delete_folder"),
    // `to f(a:int)->int from "x.dll"` becomes calls of these.
    ("dll.wide", "text", "int", "dll_wide"),
    ("dll.plain", "text", "int", "dll_plain"),
    ("dll.whole", "uint", "int", "dll_whole"),
    ("dll.call_int", "text,text,[int]", "int", "dll_int!"),
    ("dll.call_uint", "text,text,[int]", "uint", "dll_uint!"),
    ("dll.call_flag", "text,text,[int]", "flag", "dll_flag!"),
    ("dll.call_num", "text,text,[int]", "num", "dll_num!"),
    ("dll.call_text", "text,text,[int]", "text", "dll_text!"),
    ("dll.call", "text,text,[int]", "", "dll_nothing!"),
    ("dll.error", "", "int", "dll_error"),
    ("dll.memory", "int", "uint", "dll_memory!"),
    ("dll.free", "uint", "", "dll_free"),
    ("dll.read", "uint,int", "int", "dll_read!"),
    ("dll.write", "uint,int,int", "", "dll_write!"),
    ("dll.read_text", "uint,flag", "text", "dll_read_text!"),
    ("process.run", "text", "text", "process_run"),
    ("process.code", "", "int", "process_code"),
    ("process.start", "text,int,int", "int?", "process_start"),
    ("process.read", "int", "text", "process_read"),
    ("process.write", "int,text", "", "process_write"),
    ("process.resize", "int,int,int", "", "process_resize"),
    ("process.running", "int", "flag", "process_running"),
    ("process.stop", "int", "", "process_stop"),
    ("shell.row_at", "text,int,int", "int", "screen_row_at"),
    ("web.open", "int", "flag", "web_open"),
    ("web.open_all", "int", "flag", "web_open_all"),
    ("web.next", "", "flag", "web_next"),
    ("web.method", "", "text", "web_method"),
    ("web.query", "text", "text", "web_query"),
    ("web.form", "text", "text", "web_form"),
    ("web.body", "", "text", "web_body"),
    ("web.header", "text", "text", "web_header"),
    ("web.cookie", "text", "text", "web_cookie"),
    ("web.part", "text", "text", "web_part"),
    ("web.match", "text", "flag", "web_match"),
    ("web.send", "text", "", "web_html"),
    ("web.send_text", "text", "", "web_text"),
    ("web.send_json", "text", "", "web_json"),
    ("web.send_file", "text", "flag", "web_file"),
    ("web.redirect", "text", "", "web_redirect"),
    ("web.status", "int", "", "web_status"),
    ("web.set_cookie", "text,text", "", "web_set_cookie"),
    ("web.escape", "text", "text", "web_escape"),
    ("web.url", "text", "text", "web_url"),
    ("web.page", "text,text", "text", "web_page"),
    ("web.live", "", "text", "web_live"),
    ("web.close", "", "", "web_close"),
    ("web.get", "text", "text?", "web_get"),
    ("web.download", "text,text", "flag", "web_save"),
    ("web.ask", "text,text,[text],text", "WebReply?", "web_ask"),
    ("json.get", "text,text", "text?", "json_get"),
    ("json.items", "text,text", "[text]", "json_items"),
    ("time.now", "", "int", "time_now"),
    ("time.text", "int,text", "text", "time_text"),
    ("time.read", "text,text", "int?", "time_read"),
    ("time.add", "int,int,text", "int", "time_add!"),
    ("time.part", "int,text", "int", "time_part!"),
    ("error", "", "text", "error"),
    ("icon", "[text],text,int", "text", "icon"),
    ("env", "text", "text?", "env"),
    ("set_env", "text,text", "", "set_env"),
    ("read_bytes", "text", "[int]?", "read_bytes"),
    ("write_bytes", "text,[int]", "flag", "write_bytes"),
    ("copy_file", "text,text", "flag", "copy_file"),
    ("file_size", "text", "int?", "file_size"),
    ("file_time", "text", "int?", "file_time"),
    ("web.run", "int,to()", "flag", "page_run"),
    ("web.run_all", "int,to()", "flag", "page_run_all"),
    ("web.write", "text,to()", "flag", "page_write"),
    ("web.show", "", "flag", "page_show"),
    ("web.path", "", "text", "page_path"),
    ("web.go", "text", "", "page_go"),
    ("web.refresh", "num", "", "page_refresh"),
    ("web.message", "text", "", "page_message"),
    ("web.name", "text", "", "page_name"),
    ("web.keep", "text,text", "", "page_save"),
    ("web.kept", "text", "text", "page_saved"),
    ("web.theme", "text", "", "page_theme"),
    ("web.accent", "text", "", "page_accent"),
    ("web.back", "text", "", "page_back"),
    ("web.wide", "", "", "page_wide"),
    ("web.bar", "", "", "page_bar"),
    ("web.contents", "", "", "page_contents"),
    ("web.tile", "text", "", "page_tile"),
    ("web.title", "text", "", "page_title"),
    ("web.heading", "text", "", "page_heading"),
    ("web.text", "text", "", "page_text"),
    ("web.note", "text", "", "page_note"),
    ("web.code", "text,text", "", "page_code"),
    ("web.line", "", "", "page_line"),
    ("web.space", "num", "", "page_space"),
    ("web.list", "[text]", "", "page_list"),
    ("web.table", "[text],[[text]]", "", "page_table"),
    ("web.progress", "num", "", "page_progress"),
    ("web.link", "text,text", "", "page_link"),
    ("web.image", "text,num", "", "page_image"),
    ("web.file", "text,text", "", "page_file"),
    ("web.icon", "num,text,[text]", "", "page_icon"),
    ("web.html", "text", "", "page_html"),
    ("web.button", "text", "flag", "page_button"),
    ("web.input", "text,text", "text", "page_input"),
    ("web.password", "text,text", "text", "page_password"),
    ("web.area", "text,text,int", "text", "page_area"),
    ("web.check", "text,flag", "flag", "page_check"),
    ("web.toggle", "text,flag", "flag", "page_toggle"),
    ("web.slider", "text,num,num,num", "num", "page_slider"),
    ("web.choose", "text,[text],int", "int", "page_choose"),
    ("web.tabs", "[text],int", "int", "page_tabs"),
    ("web.search", "text", "", "page_search"),
    ("web.row", "", "", "page_row"),
    ("web.card", "", "", "page_card"),
    ("web.columns", "int", "", "page_columns"),
    ("web.side", "", "", "page_side"),
    ("web.end", "", "", "page_end"),
    ("web.motion", "text", "", "page_motion!"),
    ("web.box", "text", "", "page_box!"),
    ("web.style", "text,text", "", "page_style!"),
    ("web.drawing", "num", "", "page_drawing"),
    ("shared.file", "text", "flag", "shared_file"),
    ("shared.get", "text", "text", "shared_get"),
    ("$", "text", "", "command!"),
    // For the compiler that is written in Kinetica.
    ("kin.host", "text,text", "text", "host"),
    ("shared.set", "text,text", "", "shared_set"),
    ("shared.add", "text,int", "int", "shared_add"),
    ("shared.push", "text,text", "", "shared_push"),
    ("shared.list", "text", "[text]", "shared_list"),
    ("shared.remove", "text,text", "flag", "shared_remove"),
];
/// Names that stand before a dot: `draw.line`.
pub const MODULES: &[&str] = &["shell", "kui", "web", "draw", "world", "json", "time", "shared", "process", "clipboard", "bg", "cli", "db", "hash", "net", "kin", "dll"];
pub const STR_METHODS: &[(&str, &str, &str, &str)] = &[
    ("len", "", "int", "str_len"),
    ("columns", "", "int", "str_columns"),
    ("trim", "", "text", "str_trim"),
    ("trim_start", "", "text", "str_trim_start"),
    ("trim_end", "", "text", "str_trim_end"),
    ("is_letters", "", "flag", "str_is_letters"),
    ("is_digits", "", "flag", "str_is_digits"),
    ("count", "text", "int", "str_count"),
    ("find_last", "text", "int?", "str_find_last"),
    ("upper", "", "text", "str_upper"),
    ("lower", "", "text", "str_lower"),
    ("contains", "text", "flag", "str_contains"),
    ("starts_with", "text", "flag", "str_starts"),
    ("ends_with", "text", "flag", "str_ends"),
    ("find", "text", "int?", "str_find"),
    ("replace", "text,text", "text", "str_replace"),
    ("fits", "text", "flag", "str_fits!"),
    ("groups", "text", "[text]?", "str_groups!"),
    ("find_all", "text", "[text]", "str_find_all!"),
    ("replace_all", "text,text", "text", "str_replace_all!"),
    ("split", "text", "[text]", "str_split"),
    ("lines", "", "[text]", "str_lines"),
    ("chars", "", "[text]", "str_chars"),
    ("bytes", "", "[int]", "str_bytes"),
    ("slice", "int,int", "text", "str_slice"),
    ("repeat", "int", "text", "str_repeat!"),
    ("pad_left", "int", "text", "str_pad_left"),
    ("pad_right", "int", "text", "str_pad_right"),
];
pub const MAP_METHODS: &[&str] = &["len", "get", "contains", "remove", "keys", "values", "clear"];
pub const LIST_METHODS: &[&str] =
    &["len", "push", "pop", "insert", "remove", "clear", "sort", "reverse", "contains", "slice", "join", "map", "filter", "sum", "min", "max", "any", "all", "count", "find", "first", "last", "index", "unique"];
pub const TASK_METHODS: &[&str] = &["done", "wait"];
/// Those that take a function.
const EACH: &[&str] = &["map", "filter", "sort", "any", "all", "count", "find"];
pub const SPECIAL: &[&str] = &["say", "text", "int", "uint", "num", "flag", "abs", "min", "max", "sqrt", "floor", "pow", "len", "parallel"];

/// Built-in functions whose names a program may use for something else.
const SOFT: &[&str] = &["sin", "cos", "tan", "atan2", "exp", "log", "round", "ceil", "chr", "ord", "error", "icon", "env", "set_env", "diff", "delete_folder"];

/// These are functions too, but a variable may have such a name.
const TYPES: &[&str] = &["text", "int", "uint", "num", "flag"];
/// Words that start something, so nothing of a program can be called like this.
const OURS: &[&str] = &["to", "give", "each", "repeat", "text", "int", "uint", "num", "flag"];

fn known(name: &str) -> bool {
    SPECIAL.contains(&name) && !TYPES.contains(&name) || BUILTINS.iter().any(|b| b.0 == name) && !SOFT.contains(&name)
}

fn sig_ty(s: &str) -> Ty {
    fn conv(t: &TX) -> Ty {
        match t {
            TX::Name(n, ..) => prim(n).unwrap_or_else(|| Ty::Struct(n.clone())),
            TX::List(t) => Ty::List(Box::new(conv(t))),
            TX::Opt(t) => Ty::Opt(Box::new(conv(t))),
            TX::Map(k, v) => Ty::Map(Box::new(conv(k)), Box::new(conv(v))),
            TX::Fn(a, r) => Ty::Fn(a.iter().map(conv).collect(), Box::new(r.as_ref().map_or(Ty::Unit, |r| conv(r)))),
            TX::Tuple(_) => Ty::Bad,
            TX::Task(t) => Ty::Task(Box::new(t.as_ref().map_or(Ty::Unit, |t| conv(t)))),
        }
    }
    if s.is_empty() { Ty::Unit } else { conv(&crate::parser::parse_type(s)) }
}
fn sig_tys(s: &str) -> Vec<Ty> {
    s.split(',').filter(|s| !s.is_empty()).map(sig_ty).collect()
}

fn prim(n: &str) -> Option<Ty> {
    Some(match n {
        "int" => Ty::I64,
        "uint" => Ty::U64,
        "num" => Ty::F64,
        "flag" => Ty::Bool,
        "text" => Ty::Str,
        _ => return None,
    })
}

fn key_ok(t: &Ty) -> bool {
    matches!(t, Ty::Str | Ty::I64 | Ty::U64 | Ty::Bool | Ty::Any(_) | Ty::Bad)
}

/// The closest known name, if it is close enough to be a typo.
pub fn closest<'a>(name: &str, all: impl Iterator<Item = &'a str>) -> Option<String> {
    /// Edit distance where swapping two neighbors counts as one mistake.
    fn dist(a: &str, b: &str) -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
        for i in 0..=a.len() {
            for j in 0..=b.len() {
                d[i][j] = if i == 0 || j == 0 {
                    i + j
                } else {
                    let mut m = (d[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as usize).min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
                    if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                        m = m.min(d[i - 2][j - 2] + 1);
                    }
                    m
                }
            }
        }
        d[a.len()][b.len()]
    }
    let limit = match name.chars().count() {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    let mut v: Vec<(usize, &str)> = all.map(|n| (dist(name, n), n)).filter(|x| x.0 <= limit && x.0 > 0).collect();
    v.sort();
    v.first().map(|x| x.1.to_string())
}

impl Env {
    pub fn resolve(&self, t: &TX, out: &mut Vec<Diag>) -> Ty {
        match t {
            TX::List(t) => Ty::List(Box::new(self.resolve(t, out))),
            TX::Opt(t) => Ty::Opt(Box::new(self.resolve(t, out))),
            TX::Task(t) => Ty::Task(Box::new(t.as_ref().map_or(Ty::Unit, |t| self.resolve(t, out)))),
            // Such a type is a struct that `collect` makes.
            TX::Tuple(v) => Ty::Struct(tuple_name(&v.iter().map(|t| self.resolve(t, out)).collect::<Vec<_>>())),
            TX::Fn(a, r) => Ty::Fn(a.iter().map(|t| self.resolve(t, out)).collect(), Box::new(r.as_ref().map_or(Ty::Unit, |r| self.resolve(r, out)))),
            TX::Map(k, v) => {
                let n = out.len();
                let kt = self.resolve(k, out);
                if out.len() == n && !key_ok(&kt) {
                    let p = match &**k {
                        TX::Name(_, p, _) => *p,
                        _ => Pos { line: 1, col: 1 },
                    };
                    out.push(Diag::new("E225", p, format!("{kt} cannot be a map key")).hint("keys are text, int, uint or flag"));
                }
                Ty::Map(Box::new(kt), Box::new(self.resolve(v, out)))
            }
            TX::Name(n, p, e) => {
                if let Some(t) = prim(n) {
                    return t;
                }
                if self.structs.contains_key(n) {
                    return Ty::Struct(n.clone());
                }
                if self.enums.contains_key(n) {
                    return Ty::Enum(n.clone());
                }
                if let Some(t) = self.letters.borrow().get(n) {
                    return t.clone();
                }
                let d = Diag::new("E201", *p, format!("unknown type `{n}`"));
                let alias = match n.as_str() {
                    "integer" | "i32" | "Int" | "i16" | "i8" | "isize" => Some("int"),
                    "unsigned" | "u32" | "u8" | "u16" | "usize" => Some("uint"),
                    "float" | "number" | "f32" | "double" | "Float" => Some("num"),
                    "string" | "String" => Some("text"),
                    "boolean" | "Bool" => Some("flag"),
                    _ => None,
                };
                let near = alias.map(String::from).or_else(|| {
                    closest(n, self.structs.keys().chain(self.enums.keys()).map(|s| s.as_str()).chain(["int", "uint", "num", "flag", "text"]))
                });
                out.push(match near {
                    Some(a) => d.replace(*p, *e, a),
                    None => {
                        let mut d = d.hint(if letter(n) {
                            "a letter for any type stands in the parameters of a function: `to first(xs: [T]) -> T?`"
                        } else {
                            "types: int uint num flag text [T] {K: V} T? to(T) -> T, a thing or a kind"
                        });
                        d.pending = !letter(n);
                        d
                    }
                });
                Ty::Bad
            }
        }
    }

    /// Collects signatures from all items. Bodies are not looked at.
    pub fn collect(&mut self, items: &[&Item]) -> Vec<Diag> {
        let mut out = vec![];
        for it in items {
            if let Item::Import(n, _) = it {
                self.modules.insert(n.rsplit('/').next().unwrap().to_string());
            }
            if let Item::Struct(s) = it {
                if prim(&s.name).is_some() || known(&s.name) || self.structs.insert(s.name.clone(), vec![]).is_some() {
                    out.push(Diag::new("E202", s.pos, format!("`{}` is already defined", s.name)).hint("choose another name"));
                }
            }
            if let Item::Enum(s) = it {
                if prim(&s.name).is_some() || known(&s.name) || self.structs.contains_key(&s.name) || self.enums.insert(s.name.clone(), vec![]).is_some() {
                    out.push(Diag::new("E202", s.pos, format!("`{}` is already defined", s.name)).hint("choose another name"));
                }
            }
        }
        let mut big = vec![];
        for it in items {
            match it {
                Item::Struct(s) => {
                    let mut fs: Vec<(String, Ty)> = vec![];
                    for (n, p, t) in &s.fields {
                        if fs.iter().any(|f| f.0 == *n) {
                            out.push(Diag::new("E202", *p, format!("field `{n}` is already defined")));
                            continue;
                        }
                        let ty = self.resolve(t, &mut out);
                        if ty == Ty::Struct(s.name.clone()) {
                            out.push(Diag::new("E203", *p, format!("`{}` contains itself", s.name)).hint(format!("{n}: {}?", s.name)));
                        }
                        fs.push((n.clone(), ty));
                    }
                    self.structs.insert(s.name.clone(), fs);
                    if s.defaults.iter().any(|d| d.is_some()) {
                        self.defaults.insert(s.name.clone(), s.defaults.clone());
                    }
                }
                Item::Fn(f) => {
                    if known(&f.name) || OURS.contains(&f.name.as_str()) || self.fns.contains_key(&f.name) || self.structs.contains_key(&f.name) || self.enums.contains_key(&f.name) {
                        // Of a name that is also in a file that is used, the program itself can be changed.
                        let mine = items.iter().find_map(|i| match i {
                            Item::Fn(x) if x.name == f.name && x.pos.file() == 0 && f.pos.file() > 0 => Some(x.pos),
                            _ => None,
                        });
                        let d = Diag::new("E202", mine.unwrap_or(f.pos), format!("`{}` is already defined", f.name));
                        out.push(d.hint(if mine.is_some() { "a file that you `use` has a function with this name: choose another name, or use that one" } else { "choose another name" }));
                        continue;
                    }
                    let mut ls = vec![];
                    f.params.iter().for_each(|p| letters(&p.ty, &mut ls));
                    ls.retain(|l| !self.structs.contains_key(l) && !self.enums.contains_key(l));
                    if !ls.is_empty() {
                        self.any.insert(f.name.clone(), f.clone());
                    }
                    *self.letters.borrow_mut() = ls.into_iter().map(|l| (l.clone(), Ty::Any(l))).collect();
                    let params: Vec<_> =
                        f.params.iter().map(|p| (p.name.clone(), self.resolve(&p.ty, &mut out), p.is_mut)).collect();
                    let ret = f.ret.as_ref().map_or(Ty::Unit, |t| self.resolve(t, &mut out));
                    if let Some(TX::Tuple(v)) = &f.ret
                        && let Ty::Struct(n) = &ret
                    {
                        // The types were checked a moment ago.
                        let fs = v.iter().enumerate().map(|(i, t)| (format!("{}", i + 1), self.resolve(t, &mut vec![]))).collect();
                        self.structs.insert(n.clone(), fs);
                    }
                    if f.params.iter().any(|p| p.default.is_some()) {
                        self.defaults.insert(f.name.clone(), f.params.iter().map(|p| p.default.clone()).collect());
                    }
                    self.letters.borrow_mut().clear();
                    if let Some(p) = f.params.iter().find(|p| p.default.is_some()).filter(|_| self.any.contains_key(&f.name)) {
                        out.push(Diag::new("E235", p.pos, "a function for any type has no default values"));
                    }
                    if matches!(&f.ret, Some(TX::Tuple(_))) && params.iter().any(|p| p.1.has_any()) {
                        out.push(Diag::new("E235", f.pos, "a function for any type gives one result").hint("give a list, or make a thing for the results"));
                    }
                    self.fns.insert(f.name.clone(), Sig { params, ret });
                }
                Item::Enum(s) => {
                    let mut vs: Vec<(String, Vec<(String, Ty)>)> = vec![];
                    for (n, p, fields) in &s.variants {
                        if vs.iter().any(|v| v.0 == *n) {
                            out.push(Diag::new("E202", *p, format!("case `{n}` is already defined")));
                            continue;
                        }
                        let mut fs: Vec<(String, Ty)> = vec![];
                        for (f, p, t) in fields {
                            if fs.iter().any(|x| x.0 == *f) {
                                out.push(Diag::new("E202", *p, format!("field `{f}` is already defined")));
                            }
                            fs.push((f.clone(), self.resolve(t, &mut out)));
                        }
                        vs.push((n.clone(), fs));
                    }
                    self.enums.insert(s.name.clone(), vs);
                }
                Item::Import(..) => {}
                Item::Const(n, p, e) => {
                    let mut k = e.k.clone();
                    let ty = match &k {
                        EK::List(_) | EK::Map(_) | EK::Fill(..) | EK::Call(..) | EK::Field(..) | EK::Method(..) if plain(e) => {
                            big.push((n, e));
                            Ty::Bad
                        }
                        EK::Int(_) => Ty::I64,
                        EK::Float(_) => Ty::F64,
                        EK::Bool(_) => Ty::Bool,
                        EK::Str(v) if v.iter().all(|p| matches!(p, SPart::Lit(_))) => Ty::Str,
                        EK::Neg(x) if matches!(x.k, EK::Int(_)) => Ty::I64,
                        EK::Neg(x) if matches!(x.k, EK::Float(_)) => Ty::F64,
                        _ => {
                            out.push(Diag::new("E204", e.pos, "a constant is a number, string, flag, or a list, map or thing of them"));
                            k = EK::Int(0);
                            Ty::Bad
                        }
                    };
                    if known(n) || self.consts.insert(n.clone(), (k, ty)).is_some() {
                        out.push(Diag::new("E202", *p, format!("`{n}` is already defined")));
                    }
                }
            }
        }
        for it in items {
            let list: Vec<(&Expr, Ty)> = match it {
                Item::Struct(s) => s.defaults.iter().zip(self.structs.get(&s.name).into_iter().flatten()).filter_map(|(d, f)| Some((d.as_ref()?, f.1.clone()))).collect(),
                Item::Fn(f) => match self.fns.get(&f.name) {
                    Some(s) => f.params.iter().zip(&s.params).filter_map(|(p, s)| Some((p.default.as_ref()?, s.1.clone()))).collect(),
                    None => vec![],
                },
                _ => vec![],
            };
            for (e, t) in list {
                if !plain(e) || matches!(&e.k, EK::Var(n) if self.fns.contains_key(n)) {
                    out.push(Diag::new("E204", e.pos, "a default value is a number, string, flag, none, or a list, map or thing of them"));
                    continue;
                }
                let mut c = Ck::new(self, "");
                c.want(e, &t, "default");
                out.extend(c.out);
            }
        }
        // In the order of the file, so that one constant can use an earlier one.
        // A constant in itself would never end; without such ones all others do.
        let round: Vec<bool> = big.iter().map(|b: &(&String, &Expr)| in_itself(&self.consts, b.0, b.1, &mut vec![])).collect();
        for ((n, e), _) in big.iter().zip(&round).filter(|x| *x.1) {
            out.push(Diag::new("E203", e.pos, format!("`{n}` contains itself")));
            self.consts.insert((*n).clone(), (EK::Int(0), Ty::Bad));
        }
        for ((n, e), _) in big.into_iter().zip(&round).filter(|x| !x.1) {
            let mut c = Ck::new(self, "");
            let t = c.expr(e, None);
            let mut d = c.out;
            if d.is_empty() && t.ty.has_bad() {
                d.push(Diag::new("E209", e.pos, format!("the type of `{n}` is not clear")).hint("an empty constant is not useful; create it in a function"));
            }
            if d.is_empty() {
                self.consts.insert(n.clone(), (e.k.clone(), t.ty.clone()));
                self.built.insert(n.clone(), t);
            }
            out.extend(d);
        }
        out
    }
}

/// Whether a name can be a letter for any type.
fn letter(n: &str) -> bool {
    n.len() == 1 && n.as_bytes()[0].is_ascii_uppercase()
}
fn letters(t: &TX, out: &mut Vec<String>) {
    match t {
        TX::Name(n, ..) if letter(n) && !out.contains(n) => out.push(n.clone()),
        TX::Name(..) => {}
        TX::List(t) | TX::Opt(t) => letters(t, out),
        TX::Map(k, v) => {
            letters(k, out);
            letters(v, out);
        }
        TX::Fn(a, r) => {
            a.iter().for_each(|t| letters(t, out));
            if let Some(r) = r {
                letters(r, out);
            }
        }
        TX::Tuple(v) => v.iter().for_each(|t| letters(t, out)),
        TX::Task(t) => t.iter().for_each(|t| letters(t, out)),
    }
}

struct Ck<'a> {
    env: &'a Env,
    needs: Vec<Need>,
    /// The type that the place of a built-in call wants.
    expect: Option<Ty>,
    locals: Vec<Local>,
    scopes: Vec<HashMap<String, usize>>,
    /// Loop variables and parameters cannot be reassigned; the text says why.
    fixed: HashMap<usize, &'static str>,
    params: Vec<Param>,
    ret: Ty,
    loops: u32,
    out: Vec<Diag>,
    fn_name: String,
    /// Built constants of this function and their hidden locals.
    used: Vec<(String, usize)>,
    /// The checked value before the dot of `value.function()`.
    ready: Option<TE>,
    inner: Vec<TFunc>,
    /// Integers may stand for f64 in the arguments of `draw` and `window`.
    loose: bool,
    /// Whether there is a `?` in it.
    tries: bool,
    /// Inside of `map`, `filter` and the like, where nothing can end the function.
    short: u32,
}

/// Whether the value of a constant needs the constant `n`.
fn in_itself(consts: &HashMap<String, (EK, Ty)>, n: &str, e: &Expr, seen: &mut Vec<String>) -> bool {
    let mut all = |v: Vec<&Expr>| v.into_iter().any(|x| in_itself(consts, n, x, seen));
    match &e.k {
        EK::Neg(x) => all(vec![x]),
        EK::List(v) => all(v.iter().collect()),
        EK::Fill(a, b) => all(vec![a, b]),
        EK::Map(v) => all(v.iter().flat_map(|x| [&x.0, &x.1]).collect()),
        EK::Method(_, _, _, a) | EK::Call(_, a) => all(a.iter().map(|a| &a.e).collect()),
        EK::Var(x) if x == n => true,
        EK::Var(x) if !seen.contains(x) => {
            seen.push(x.clone());
            consts.get(x).is_some_and(|c| in_itself(consts, n, &Expr { k: c.0.clone(), pos: e.pos, end: e.end }, seen))
        }
        _ => false,
    }
}

/// Can this be the value of a constant?
fn plain(e: &Expr) -> bool {
    match &e.k {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::None | EK::Var(_) => true,
        EK::Str(v) => v.iter().all(|p| matches!(p, SPart::Lit(_))),
        EK::Neg(x) => plain(x),
        EK::List(v) => v.iter().all(plain),
        EK::Fill(a, b) => plain(a) && plain(b),
        EK::Map(v) => v.iter().all(|x| plain(&x.0) && plain(&x.1)),
        EK::Field(b, ..) => matches!(&b.k, EK::Var(n) if n.starts_with(|c: char| c.is_uppercase())),
        EK::Method(b, _, _, a) => matches!(&b.k, EK::Var(n) if n.starts_with(|c: char| c.is_uppercase())) && a.iter().all(|a| plain(&a.e)),
        EK::Call(n, a) => n.starts_with(|c: char| c.is_uppercase()) && a.iter().all(|a| plain(&a.e)),
        _ => false,
    }
}

/// Checks one function body.
pub fn check_fn(env: &Env, f: &Func) -> (Option<TFunc>, Vec<Diag>) {
    if !env.any.contains_key(&f.name) {
        return check_body(env, f, &f.name);
    }
    // What the letters are is not known here, but all the rest can be checked.
    let mut ls = vec![];
    f.params.iter().for_each(|p| letters(&p.ty, &mut ls));
    ls.retain(|l| !env.structs.contains_key(l) && !env.enums.contains_key(l));
    *env.letters.borrow_mut() = ls.into_iter().map(|l| (l, Ty::Bad)).collect();
    let (_, mut d) = check_body(env, f, &f.name);
    env.letters.borrow_mut().clear();
    d.retain(|d| d.code != "E209");
    (None, d)
}

/// Checks a function for any type with the types of a call.
pub fn check_need(env: &Env, n: &Need) -> (Option<TFunc>, Vec<Diag>) {
    let f = &env.any[&n.of];
    if n.name.len() > 400 {
        return (None, vec![Diag::new("E235", n.pos, format!("`{}` calls itself with ever longer types", n.of))]);
    }
    *env.letters.borrow_mut() = n.types.iter().cloned().collect();
    let (t, mut d) = check_body(env, f, &n.name);
    env.letters.borrow_mut().clear();
    let what = n.types.iter().map(|(l, t)| format!("{l} is {t}")).collect::<Vec<_>>().join(", ");
    for d in &mut d {
        if d.cause.is_none() {
            d.cause = Some(format!("{what} in the call at line {}", n.pos.row()));
        }
    }
    (t, d)
}

fn check_body(env: &Env, f: &Func, name: &str) -> (Option<TFunc>, Vec<Diag>) {
    let Some(sig) = env.fns.get(&f.name) else { return (None, vec![]) };
    let now = env.letters.borrow().clone();
    let sig = &Sig { params: sig.params.iter().map(|p| (p.0.clone(), p.1.with(&now), p.2)).collect(), ret: sig.ret.with(&now) };
    let mut c = Ck {
        env,
        needs: vec![],
        expect: None,
        locals: vec![],
        scopes: vec![HashMap::new()],
        fixed: HashMap::new(),
        params: f.params.clone(),
        ret: sig.ret.clone(),
        loops: 0,
        out: vec![],
        used: vec![],
        ready: None,
        inner: vec![],
        loose: false,
        tries: false,
        short: 0,
        fn_name: f.name.clone(),
    };
    if f.name == "main" && (!f.params.is_empty() || f.ret.is_some()) {
        c.out.push(Diag::new("E205", f.pos, "`main` takes no parameters and returns nothing").hint("use `args()` and `exit(code)`"));
    }
    for (i, p) in f.params.iter().enumerate() {
        let Some((_, ty, is_mut)) = sig.params.get(i).cloned() else { break };
        if c.scopes[0].contains_key(&p.name) {
            c.out.push(Diag::new("E202", p.pos, format!("parameter `{}` is already defined", p.name)));
        }
        let id = c.locals.len();
        c.locals.push(Local { name: p.name.clone(), ty, is_mut_param: is_mut });
        c.scopes[0].insert(p.name.clone(), id);
        if !is_mut {
            c.fixed.insert(id, "a parameter");
        }
    }
    let body = c.block(&f.body);
    let mut body = [c.constants(f.pos), body].concat();
    if c.out.is_empty() {
        body = c.lifted(body);
    }
    if c.ret != Ty::Unit && !ends(&f.body) {
        c.out.push(Diag::new("E206", f.pos, format!("`{}` can end without returning {}", f.name, sig.ret)).hint("add a `give` at the end"));
    }
    let ok = c.out.is_empty();
    let t = TFunc { name: name.into(), nparams: f.params.len(), locals: c.locals, ret: sig.ret.clone(), body, inner: c.inner, needs: c.needs };
    (ok.then_some(t), c.out)
}


/// True when control can never fall out of the end of these statements.
fn ends(b: &[Stmt]) -> bool {
    fn has_break(b: &[Stmt]) -> bool {
        b.iter().any(|s| match &s.k {
            SK::Break => true,
            SK::If(_, a, b) => has_break(a) || has_break(b),
            SK::Match(_, arms) => arms.iter().any(|a| has_break(&a.body)),
            _ => false,
        })
    }
    b.iter().any(|s| match &s.k {
        SK::Return(_) => true,
        SK::If(_, a, b) => ends(a) && ends(b),
        // Every value has a case, or it is an error.
        SK::Match(_, arms) => !arms.is_empty() && arms.iter().all(|a| ends(&a.body)),
        SK::While(c, b) => matches!(c.k, EK::Bool(true)) && !has_break(b),
        SK::Expr(e) => matches!(&e.k, EK::Call(n, _) if n == "exit"),
        _ => false,
    })
}

fn tuple_name(v: &[Ty]) -> String {
    format!("({})", v.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", "))
}

fn bad(pos: Pos) -> TE {
    TE { k: TK::Int(0), ty: Ty::Bad, pos }
}

fn root(e: &TE) -> Option<&TK> {
    match &e.k {
        TK::Local(_) => Some(&e.k),
        TK::Field(b, _) | TK::Index(b, _) => root(b),
        _ => None,
    }
}

impl<'a> Ck<'a> {
    fn new(env: &'a Env, name: &str) -> Self {
        Ck {
            env,
            needs: vec![],
            expect: None,
            locals: vec![],
            scopes: vec![HashMap::new()],
            fixed: HashMap::new(),
            params: vec![],
            ret: Ty::Unit,
            loops: 0,
            out: vec![],
            fn_name: name.into(),
            used: vec![],
            ready: None,
            inner: vec![],
            loose: false,
            tries: false,
            short: 0,
        }
    }
}
impl<'a> Ck<'a> {
    fn err(&mut self, d: Diag) {
        self.out.push(d);
    }

    fn block(&mut self, b: &[Stmt]) -> Vec<TS> {
        let first = self.locals.len();
        let mut v = vec![];
        self.scopes.push(HashMap::new());
        for s in b {
            self.stmt(s, &mut v);
        }
        self.scopes.pop();
        let gone: Vec<usize> = (first..self.locals.len()).filter(|i| self.locals[*i].ty.is_heap() && !self.used.iter().any(|u| u.1 == *i)).collect();
        if !gone.is_empty() {
            v.push(TS::Drop(gone));
        }
        v
    }

    fn new_local(&mut self, name: &str, ty: Ty) -> usize {
        let id = self.locals.len();
        self.locals.push(Local { name: name.into(), ty, is_mut_param: false });
        self.scopes.last_mut().unwrap().insert(name.into(), id);
        id
    }

    fn find(&self, n: &str) -> Option<(TK, Ty)> {
        for s in self.scopes.iter().rev() {
            if let Some(i) = s.get(n) {
                return Some((TK::Local(*i), self.locals[*i].ty.clone()));
            }
        }
        None
    }

    /// `a, b = f()` and `a, b = b, a`. Everything is computed before anything changes.
    fn unpack(&mut self, names: &[(String, Pos)], e: &Expr, v: &mut Vec<TS>) {
        let at = |n: String, k: Option<usize>| {
            let base = Expr { k: EK::Var(n), pos: e.pos, end: e.end };
            match k {
                Some(i) => Expr { k: EK::Field(Box::new(base), format!("{}", i + 1), e.pos), pos: e.pos, end: e.end },
                None => base,
            }
        };
        let mut parts = vec![];
        if let EK::Tuple(xs) = &e.k {
            for x in xs {
                let t = self.expr(x, None);
                let n = format!("<{}>", self.locals.len());
                if t.ty == Ty::Unit {
                    self.err(Diag::new("E204", x.pos, "this call returns nothing"));
                }
                let (ty, pos) = (if t.ty == Ty::Unit { Ty::Bad } else { t.ty.clone() }, t.pos);
                let id = self.new_local(&n, ty.clone());
                v.push(TS::Set(TE { k: TK::Local(id), ty, pos }, None, t));
                parts.push(at(n, None));
            }
        } else {
            let t = self.expr(e, None);
            match &t.ty {
                Ty::Bad => {}
                Ty::Struct(s) if s.starts_with('(') => {
                    let count = self.env.structs[s].len();
                    let (n, ty, pos) = (format!("<{}>", self.locals.len()), t.ty.clone(), t.pos);
                    let id = self.new_local(&n, ty.clone());
                    v.push(TS::Set(TE { k: TK::Local(id), ty, pos }, None, t));
                    parts = (0..count).map(|i| at(n.clone(), Some(i))).collect();
                }
                o => {
                    let d = Diag::new("E204", e.pos, format!("this gives one value, {o}"));
                    self.err(d.hint("a function with several results is `to f() -> (int, text)`"));
                }
            }
        }
        if parts.len() != names.len() && !parts.is_empty() {
            self.err(Diag::new("E212", names[0].1, format!("{} names for {} values", names.len(), parts.len())).hint("`_` leaves a value out"));
            return;
        }
        for (i, (n, p)) in names.iter().enumerate().filter(|x| x.1.0 != "_") {
            let target = Expr { k: EK::Var(n.clone()), pos: *p, end: Pos { col: p.col + n.chars().count() as u32, ..*p } };
            match parts.get(i) {
                Some(x) => self.assign(&target, &None, None, x, v),
                // After an error the name still exists.
                None if self.find(n).is_none() => drop(self.new_local(n, Ty::Bad)),
                None => {}
            }
        }
    }

    /// `expect a == b` tells both values when it fails.
    fn expect_stmt(&mut self, e: &Expr, pos: Pos, v: &mut Vec<TS>) {
        let te = |k, ty| TE { k, ty, pos };
        let mut text = vec![te(TK::Str("expected ".into()), Ty::Str)];
        let cond = match &e.k {
            EK::Bin(op, a, b) if op.is_cmp() => {
                let t = self.want(e, &Ty::Bool, "condition");
                let TE { k: TK::Bin(_, l, r), .. } = t else { return };
                let mut both = vec![];
                for x in [*l, *r] {
                    let ty = x.ty.clone();
                    let id = self.new_local(&format!("<{}>", self.locals.len()), ty.clone());
                    let y = te(TK::Local(id), ty.clone());
                    v.push(TS::Set(y.clone(), None, x));
                    both.push(y);
                }
                let _ = (a, b);
                for (i, x) in both.iter().enumerate() {
                    if i == 1 {
                        let word = match op {
                            Op::Eq => "",
                            Op::Ne => "not ",
                            o => o.text(),
                        };
                        text.push(te(TK::Str(if word.is_empty() || *op == Op::Ne { format!(", {}got ", "") } else { format!(" {word} ") }), Ty::Str));
                    }
                    // `expect got == wanted`: the message names the wanted value first.
                    let x = if matches!(op, Op::Eq) { &both[1 - i] } else { x };
                    text.push(te(TK::ToStr(Box::new(x.clone()), None, true), Ty::Str));
                }
                if *op == Op::Ne {
                    text = vec![te(TK::Str("expected another value than ".into()), Ty::Str), te(TK::ToStr(Box::new(both[0].clone()), None, true), Ty::Str)];
                }
                let r = both.pop().unwrap();
                te(TK::Bin(*op, Box::new(both.pop().unwrap()), Box::new(r)), Ty::Bool)
            }
            _ => {
                text = vec![te(TK::Str("this is not true".into()), Ty::Str)];
                self.want(e, &Ty::Bool, "condition")
            }
        };
        let text = if text.len() == 1 { text.pop().unwrap() } else { te(TK::Concat(text), Ty::Str) };
        let fail = te(TK::Rt("expect_failed", vec![text, te(TK::Int(pack(pos)), Ty::I64)]), Ty::Unit);
        v.push(TS::If(cond, vec![], vec![TS::Expr(fail)]));
    }

    /// `fn(x) ...` that becomes a function of its own.
    fn lambda(&mut self, names: &[(String, Pos, Option<TX>)], body: &Expr, pos: Pos, expect: Option<&Ty>) -> TE {
        let want = match expect {
            Some(Ty::Fn(p, r)) => Some((p.clone(), (**r).clone())),
            _ => None,
        };
        if let Some((p, _)) = &want
            && p.len() != names.len()
        {
            self.err(Diag::new("E212", pos, format!("this function gets {} values, not {}", p.len(), names.len())));
            return bad(pos);
        }
        let name = format!("<fn {}:{} {}>", pos.line, pos.col, self.fn_name);
        let mut ps = vec![];
        for (i, (n, p, t)) in names.iter().enumerate() {
            ps.push(match (t, &want) {
                (Some(t), _) => self.env.resolve(t, &mut self.out),
                (None, Some((w, _))) if !w[i].has_any() => w[i].clone(),
                _ => {
                    self.err(Diag::new("E116", *p, format!("parameter `{n}` needs a type")).hint(format!("to({n}: int) ...")));
                    return bad(pos);
                }
            });
        }
        let names: Vec<_> = names.iter().map(|n| (n.0.clone(), n.1)).collect();
        let (mut c, around) = self.within(&name, &names, &ps);
        let ret = want.map(|w| w.1).filter(|r| !r.has_any());
        let b = match &ret {
            Some(r) if *r != Ty::Unit => c.want(body, r, "result"),
            _ => c.expr(body, None),
        };
        if b.ty == Ty::Bad {
            self.out.append(&mut c.out);
            return bad(pos);
        }
        let ret = ret.unwrap_or(b.ty.clone());
        let code = vec![if ret == Ty::Unit { TS::Expr(b) } else { TS::Return(Some(b), pos) }];
        self.closure(c, around, name, ps, ret, code, pos)
    }

    /// A checker for a function inside of this one. It sees the variables around it, as they are now.
    fn within(&mut self, name: &str, names: &[(String, Pos)], ps: &[Ty]) -> (Self, Vec<(usize, TK)>) {
        let mut c = Ck::new(self.env, name);
        c.locals.push(Local { name: "<self>".into(), ty: Ty::I64, is_mut_param: false });
        let mut own = HashMap::new();
        for ((n, p), t) in names.iter().zip(ps) {
            c.check_name(n, *p);
            if own.insert(n.clone(), c.locals.len()).is_some() {
                c.err(Diag::new("E202", *p, format!("parameter `{n}` is already defined")));
            }
            c.fixed.insert(c.locals.len(), "a parameter of `fn`");
            c.locals.push(Local { name: n.clone(), ty: t.clone(), is_mut_param: false });
        }
        let mut all: Vec<String> = self.scopes.iter().flat_map(|s| s.keys().cloned()).collect();
        all.retain(|n| !n.starts_with('<'));
        all.sort();
        all.dedup();
        let mut around = vec![];
        for n in all {
            let Some((k, ty)) = self.find(&n) else { continue };
            let id = c.new_local(&n, ty);
            c.fixed.insert(id, "from the function around this one");
            around.push((id, k));
        }
        c.scopes.push(own);
        (c, around)
    }
    /// The checked function as a value, together with the variables that it uses.
    #[allow(clippy::too_many_arguments)]
    fn closure(&mut self, mut c: Self, around: Vec<(usize, TK)>, name: String, ps: Vec<Ty>, ret: Ty, body: Vec<TS>, pos: Pos) -> TE {
        let broken = !c.out.is_empty();
        self.out.append(&mut c.out);
        if broken {
            return bad(pos);
        }
        let mut code = c.constants(pos);
        let mut used = HashSet::new();
        crate::lower::walk_stmts(&body, &mut |e| {
            if let TK::Local(i) = e.k {
                used.insert(i);
            }
        });
        let mut have = vec![];
        for (id, k) in around {
            if !used.contains(&id) {
                c.locals[id].ty = Ty::I64;
                continue;
            }
            let at = |k| TE { k, ty: c.locals[id].ty.clone(), pos };
            code.push(TS::Set(at(TK::Local(id)), None, at(TK::Captured(have.len() as i64))));
            have.push(at(k));
        }
        code.extend(body);
        let code = c.lifted(code);
        // The value before a dot may be checked twice.
        self.inner.retain(|f| f.name != name && c.inner.iter().all(|g| g.name != f.name));
        self.inner.append(&mut c.inner);
        self.needs.append(&mut c.needs);
        self.inner.push(TFunc { name: name.clone(), nparams: 1 + ps.len(), locals: c.locals, ret: ret.clone(), body: code, inner: vec![], needs: vec![] });
        TE { k: TK::Closure(name, have), ty: Ty::Fn(ps, Box::new(ret)), pos }
    }
    /// Fills the hidden locals for constants.
    fn constants(&self, pos: Pos) -> Vec<TS> {
        let one = |(n, id): &(String, usize)| {
            let t = &self.env.built[n];
            let at = |k| TE { k, ty: t.ty.clone(), pos };
            TS::Set(at(TK::Local(*id)), None, at(TK::Const(n.clone(), Box::new(t.clone()))))
        };
        self.used.iter().map(one).collect()
    }
    /// Makes every `?` a statement of its own.
    fn lifted(&mut self, body: Vec<TS>) -> Vec<TS> {
        if !self.tries {
            return body;
        }
        let ret = self.ret.clone();
        let fail = move |pos| {
            let te = |k, ty| TE { k, ty, pos };
            match &ret {
                Ty::Opt(_) => TS::Return(Some(te(TK::None, ret.clone())), pos),
                _ => TS::Expr(te(TK::Rt("none_failed", vec![te(TK::Int(pack(pos)), Ty::I64)]), Ty::Unit)),
            }
        };
        crate::lift::Lift::new(&mut self.locals, &fail).stmts(body)
    }

    /// `to add(x: int) -> int` inside of a function: a variable that holds a function.
    fn local_fn(&mut self, f: &Func, v: &mut Vec<TS>) {
        self.check_name(&f.name, f.pos);
        if let Some(p) = f.params.iter().find(|p| p.is_mut || p.default.is_some()) {
            let what = if p.is_mut { "change its parameters" } else { "have default values" };
            self.err(Diag::new("E215", p.pos, format!("a function inside of another one cannot {what}")).hint("write it at the left edge of the file"));
            return;
        }
        let ps: Vec<Ty> = f.params.iter().map(|p| self.env.resolve(&p.ty, &mut self.out)).collect();
        let ret = f.ret.as_ref().map_or(Ty::Unit, |t| self.env.resolve(t, &mut self.out));
        if ps.iter().any(|t| t.has_any()) || ret.has_any() || matches!(&ret, Ty::Struct(n) if !self.env.structs.contains_key(n)) {
            self.err(Diag::new("E235", f.pos, "a function inside of another one needs exact types and one result").hint("write it at the left edge of the file"));
            return;
        }
        let ty = Ty::Fn(ps.clone(), Box::new(ret.clone()));
        let name = format!("<fn {}:{} {}>", f.pos.line, f.pos.col, self.fn_name);
        let names: Vec<_> = f.params.iter().map(|p| (p.name.clone(), p.pos)).collect();
        let (mut c, around) = self.within(&name, &names, &ps);
        c.fn_name = format!("{} in {}", f.name, self.fn_name);
        c.ret = ret.clone();
        // Its own name, so that it can call itself.
        let me = c.locals.len();
        c.locals.push(Local { name: f.name.clone(), ty: ty.clone(), is_mut_param: false });
        c.fixed.insert(me, "a function");
        c.scopes[0].insert(f.name.clone(), me);
        let mut body = c.block(&f.body);
        let at = |k| TE { k, ty: ty.clone(), pos: f.pos };
        body.insert(0, TS::Set(at(TK::Local(me)), None, at(TK::Captured(-1))));
        if ret != Ty::Unit && !ends(&f.body) {
            c.out.push(Diag::new("E206", f.pos, format!("`{}` can end without returning {ret}", f.name)).hint("add a `give` at the end"));
        }
        let e = self.closure(c, around, name, ps, ret, body, f.pos);
        let id = self.new_local(&f.name, ty.clone());
        self.fixed.insert(id, "a function");
        v.push(TS::Set(at(TK::Local(id)), None, e));
    }

    fn check_name(&mut self, n: &str, p: Pos) {
        if known(n) || self.env.structs.contains_key(n) || self.env.enums.contains_key(n) || self.env.consts.contains_key(n) {
            self.err(Diag::new("E202", p, format!("`{n}` is already defined")).hint(format!("choose another name, like `my_{n}`")));
        }
    }

    fn stmt(&mut self, s: &Stmt, v: &mut Vec<TS>) {
        match &s.k {
            SK::Assign { target, ann, op, value } => self.assign(target, ann, *op, value, v),
            SK::Expr(e) => {
                let t = self.expr(e, None);
                let call = matches!(e.k, EK::Call(..) | EK::Method(..) | EK::Try(_) | EK::Apply(..));
                let call = call || matches!(e.k, EK::Field(..)) && t.ty == Ty::Unit;
                if !call && t.ty != Ty::Bad {
                    self.err(Diag::new("E207", e.pos, "this value is not used").hint("assign it, print it or remove it"));
                }
                v.push(TS::Expr(t));
            }
            SK::Return(e) => {
                let ret = self.ret.clone();
                let t = match e {
                    None => {
                        if ret != Ty::Unit && ret != Ty::Bad {
                            self.err(Diag::new("E204", s.pos, format!("expected {ret} after `give`")));
                        }
                        None
                    }
                    Some(e) if ret == Ty::Unit => {
                        let t = self.expr(e, None);
                        if t.ty != Ty::Bad {
                            let d = Diag::new("E204", e.pos, format!("`{}` returns nothing, got {}", self.fn_name, t.ty));
                            self.err(d.hint(format!("add `-> {}` to the function", t.ty)));
                        }
                        None
                    }
                    Some(e) => Some(self.want(e, &ret, "return type")),
                };
                v.push(TS::Return(t, s.pos));
            }
            SK::Break | SK::Continue => {
                let b = matches!(s.k, SK::Break);
                if self.loops == 0 {
                    self.err(Diag::new("E208", s.pos, format!("`{}` outside a loop", if b { "break" } else { "continue" })));
                }
                v.push(if b { TS::Break } else { TS::Continue });
            }
            SK::While(c, b) => {
                let c = self.want(c, &Ty::Bool, "condition");
                self.loops += 1;
                let b = self.block(b);
                self.loops -= 1;
                v.push(TS::While(c, b));
            }
            SK::If(Cond::Expr(c), a, b) => {
                let c = self.want(c, &Ty::Bool, "condition");
                let a = self.block(a);
                let b = self.block(b);
                v.push(TS::If(c, a, b));
            }
            SK::If(Cond::Let(n, p, e), a, b) => {
                let t = self.expr(e, None);
                let inner = match &t.ty {
                    Ty::Opt(t) => (**t).clone(),
                    Ty::Bad => Ty::Bad,
                    o => {
                        let d = Diag::new("E204", e.pos, format!("`if let` needs an optional, got {o}"));
                        self.err(d.hint("the value is always there; use a plain assignment"));
                        Ty::Bad
                    }
                };
                self.check_name(n, *p);
                let first = self.locals.len();
                self.scopes.push(HashMap::new());
                let id = self.new_local(n, inner.clone());
                self.fixed.insert(id, "an `if let` name");
                let mut a = self.block(a);
                self.scopes.pop();
                if inner.is_heap() {
                    a.push(TS::Drop(vec![first]));
                }
                let b = self.block(b);
                v.push(TS::IfLet(id, t, a, b));
            }
            SK::Match(e, arms) => self.match_stmt(e, arms, s.pos, v),
            SK::Unpack(names, e) => self.unpack(names, e, v),
            SK::Expect(e) => self.expect_stmt(e, s.pos, v),
            SK::Fn(f) => self.local_fn(f, v),
            SK::For(n, p, second, it, b) => {
                self.check_name(n, *p);
                if let Some((n, p)) = second {
                    self.check_name(n, *p);
                }
                // A map gives keys, or keys and values.
                if let Iter::List(e) = it {
                    let mark = (self.out.len(), self.locals.len());
                    let t = self.expr(e, None);
                    if let Ty::Map(kt, vt) = t.ty.clone() {
                        self.scopes.push(HashMap::new());
                        let k = self.new_local(n, *kt);
                        let mut ids = vec![k];
                        if let Some((n, _)) = second {
                            ids.push(self.new_local(n, *vt));
                        }
                        self.fixed.extend(ids.iter().map(|i| (*i, "a loop variable")));
                        self.loops += 1;
                        let mut b = self.block(b);
                        self.loops -= 1;
                        self.scopes.pop();
                        let gone: Vec<usize> = ids.iter().copied().filter(|i| self.locals[*i].ty.is_heap()).collect();
                        if !gone.is_empty() {
                            b.push(TS::Drop(gone));
                        }
                        v.push(TS::ForMap(k, ids.get(1).copied(), t, b));
                        return;
                    }
                    self.out.truncate(mark.0);
                    self.locals.truncate(mark.1);
                    self.used.retain(|u| u.1 < mark.1);
                    self.fixed.retain(|i, _| *i < mark.1);
                }
                if let Some((n2, p2)) = second {
                    let d = Diag::new("E226", *p2, "only a map gives two values");
                    self.err(d.hint(format!("each {n} in 0..xs.len()  and then {n2} = xs[{n}]")));
                }
                let (ty, a, z) = match it {
                    Iter::Range(a, z, _) => {
                        let (a, z) = self.pair(a, z, None);
                        if a.ty != Ty::Bad && z.ty != Ty::Bad && (!a.ty.is_int() || a.ty != z.ty) {
                            self.err(Diag::new("E204", a.pos, format!("a range needs two integers of one type, got {} and {}", a.ty, z.ty)));
                        }
                        (a.ty.clone(), a, Some(z))
                    }
                    Iter::List(e) => {
                        let t = self.expr(e, None);
                        let ty = match &t.ty {
                            Ty::List(t) => (**t).clone(),
                            Ty::Bad => Ty::Bad,
                            o => {
                                let d = Diag::new("E204", e.pos, format!("cannot loop over {o}"));
                                let d = match o {
                                    Ty::Str => d.replace(e.end, e.end, ".chars()"),
                                    Ty::I64 | Ty::U64 => d.replace(e.pos, e.pos, "0.."),
                                    _ => d.hint("loop over a list or a range like `0..10`"),
                                };
                                self.err(d);
                                Ty::Bad
                            }
                        };
                        (ty, t, None)
                    }
                };
                self.scopes.push(HashMap::new());
                let id = self.new_local(n, ty.clone());
                self.fixed.insert(id, "a loop variable");
                self.loops += 1;
                let mut b = self.block(b);
                self.loops -= 1;
                self.scopes.pop();
                if ty.is_heap() {
                    b.push(TS::Drop(vec![id]));
                }
                v.push(match (z, it) {
                    (Some(z), Iter::Range(_, _, inc)) => TS::ForRange(id, a, z, *inc, b),
                    _ => TS::ForList(id, a, b),
                });
            }
        }
    }

    /// Which case of which enum `n` means here.
    fn variant(&mut self, n: &str, np: Pos, owner: Option<&str>, expect: Option<&Ty>) -> Option<(String, usize)> {
        let has = |e: &str| self.env.enums.get(e).and_then(|v| v.iter().position(|v| v.0 == n));
        if let Some(o) = owner {
            if let Some(i) = has(o) {
                return Some((o.into(), i));
            }
            let all: Vec<String> = self.env.enums[o].iter().map(|v| v.0.clone()).collect();
            let list = all.join(", ");
            self.unknown("E218", "case", n, np, all);
            let d = self.out.last_mut().unwrap();
            if d.fix.is_none() {
                d.hint = Some(format!("{o} has: {list}"));
            }
            return None;
        }
        if let Some(Ty::Enum(e)) = expect
            && let Some(i) = has(e)
        {
            return Some((e.clone(), i));
        }
        let mut all: Vec<&String> = self.env.enums.keys().filter(|e| has(e).is_some()).collect();
        all.sort();
        let first = all.first()?.to_string();
        if all.len() > 1 {
            let (a, b) = (first.clone(), all[1].clone());
            self.err(Diag::new("E231", np, format!("`{n}` is a case of {a} and of {b}")).replace(np, np, format!("{a}.")));
        }
        let i = self.env.enums[&first].iter().position(|v| v.0 == n)?;
        Some((first, i))
    }

    /// Creates an enum value.
    fn make_case(&mut self, (en, tag): (String, usize), args: &[Arg], pos: Pos) -> TE {
        let vs = &self.env.enums[&en];
        let size = vs.iter().map(|v| v.1.len()).max().unwrap_or(0);
        let (name, fs) = vs[tag].clone();
        let mut slots: Vec<Option<TE>> = fs.iter().map(|_| None).collect();
        for (i, a) in args.iter().enumerate() {
            let at = match &a.name {
                None => (i < fs.len()).then_some(i),
                Some((f, _)) => fs.iter().position(|x| x.0 == *f),
            };
            match at {
                Some(i) => slots[i] = Some(self.want(&a.e, &fs[i].1, "field")),
                None => {
                    self.expr(&a.e, None);
                    if let Some((f, p)) = &a.name {
                        self.unknown("E218", "field", f, *p, fs.iter().map(|f| f.0.clone()).collect());
                    }
                }
            }
        }
        if args.len() != fs.len() || slots.iter().any(|s| s.is_none()) {
            let u = fs.iter().map(|f| format!("{}: {}", f.0, f.1)).collect::<Vec<_>>().join(", ");
            let use_it = if fs.is_empty() { name.clone() } else { format!("{name}({u})") };
            self.err(Diag::new("E212", pos, format!("`{name}` takes {} values, got {}", fs.len(), args.len())).hint(use_it));
        }
        let v = slots.into_iter().map(|s| s.unwrap_or(bad(pos))).collect();
        TE { k: TK::Variant(tag, v, size), ty: Ty::Enum(en), pos }
    }

    fn match_stmt(&mut self, e: &Expr, arms: &[Arm], pos: Pos, v: &mut Vec<TS>) {
        let subject = self.expr(e, None);
        let ty = subject.ty.clone();
        let en = match &ty {
            Ty::Enum(n) => Some(n.clone()),
            Ty::I64 | Ty::U64 | Ty::Str | Ty::Bool | Ty::Bad => None,
            t => {
                let d = Diag::new("E204", e.pos, format!("`match` does not work on {t}"));
                self.err(d.hint(if matches!(t, Ty::Opt(_)) { "use `if let x = ...`" } else { "it takes a kind, an integer, a text or a flag" }));
                None
            }
        };
        let subject_id = self.new_local("<match>", ty.clone());
        let at = |k, ty: &Ty, pos| TE { k, ty: ty.clone(), pos };
        v.push(TS::Set(at(TK::Local(subject_id), &ty, pos), None, subject));
        let mut seen: Vec<String> = vec![];
        let mut out: Vec<(Option<TE>, Vec<TS>)> = vec![];
        for arm in arms {
            let mut cond: Option<TE> = None;
            let mut names: Vec<(String, Pos, usize, Ty)> = vec![];
            for pat in &arm.pats {
                let me = at(TK::Local(subject_id), &ty, arm.pos);
                let (key, c) = match pat {
                    Pat::One(p) if en.is_some() => {
                        let en = en.as_ref().unwrap();
                        let (n, np, owner, args): (&str, Pos, Option<&str>, &[Arg]) = match &p.k {
                            EK::Var(n) => (n, p.pos, None, &[]),
                            EK::Call(n, a) => (n, p.pos, None, a),
                            EK::Field(b, n, np) if matches!(&b.k, EK::Var(o) if o == en) => (n, *np, Some(en), &[]),
                            EK::Method(b, n, np, a) if matches!(&b.k, EK::Var(o) if o == en) => (n, *np, Some(en), a),
                            _ => {
                                self.err(Diag::new("E230", p.pos, format!("a case of {en} is needed here")));
                                continue;
                            }
                        };
                        let _ = owner;
                        let Some((_, tag)) = self.variant(n, np, Some(en), None) else { continue };
                        let fs = self.env.enums[en][tag].1.clone();
                        if !args.is_empty() {
                            if args.len() != fs.len() {
                                let u = fs.iter().map(|f| f.0.clone()).collect::<Vec<_>>().join(", ");
                                self.err(Diag::new("E212", p.pos, format!("`{n}` has {} values, got {}", fs.len(), args.len())).hint(if fs.is_empty() { n.into() } else { format!("{n}({u})") }));
                            }
                            for (i, (a, f)) in args.iter().zip(&fs).enumerate() {
                                match &a.e.k {
                                    EK::Var(x) if a.name.is_none() => {
                                        if x != "_" {
                                            names.push((x.clone(), a.e.pos, i, f.1.clone()));
                                        }
                                    }
                                    _ => self.err(Diag::new("E230", a.e.pos, "a new name is needed here").hint(format!("name the value: `{n}({})`, then compare it with `if`", f.0))),
                                }
                            }
                            if arm.pats.len() > 1 && !names.is_empty() {
                                self.err(Diag::new("E230", p.pos, "several cases together cannot name their values"));
                            }
                        }
                        let tag_now = at(TK::Field(Box::new(me), 0), &Ty::I64, p.pos);
                        let c = TK::Bin(Op::Eq, Box::new(tag_now), Box::new(at(TK::Int(tag as i64), &Ty::I64, p.pos)));
                        (n.to_string(), at(c, &Ty::Bool, p.pos))
                    }
                    Pat::One(p) => {
                        let x = self.want(p, &ty, "case");
                        let key = match &x.k {
                            TK::Int(n) => format!("{n}"),
                            TK::Str(s) => format!("{s:?}"),
                            TK::Bool(b) => format!("{b}"),
                            _ => String::new(),
                        };
                        (key, at(TK::Bin(Op::Eq, Box::new(me), Box::new(x)), &Ty::Bool, p.pos))
                    }
                    Pat::Range(a, b, inc) => {
                        if !ty.is_int() && ty != Ty::Bad {
                            self.err(Diag::new("E230", a.pos, format!("a range does not fit {ty}")));
                        }
                        let (x, y) = (self.want(a, &ty, "case"), self.want(b, &ty, "case"));
                        let lo = at(TK::Bin(Op::Le, Box::new(x), Box::new(me.clone())), &Ty::Bool, a.pos);
                        let hi = at(TK::Bin(if *inc { Op::Le } else { Op::Lt }, Box::new(me), Box::new(y)), &Ty::Bool, a.pos);
                        (String::new(), at(TK::Bin(Op::And, Box::new(lo), Box::new(hi)), &Ty::Bool, a.pos))
                    }
                };
                if !key.is_empty() {
                    if seen.contains(&key) {
                        self.err(Diag::new("E230", c.pos, format!("{key} has a case already")));
                    }
                    seen.push(key);
                }
                let p = c.pos;
                cond = Some(match cond {
                    None => c,
                    Some(o) => at(TK::Bin(Op::Or, Box::new(o), Box::new(c)), &Ty::Bool, p),
                });
            }
            self.scopes.push(HashMap::new());
            let mut code = vec![];
            let mut gone = vec![];
            for (n, p, i, t) in names {
                self.check_name(&n, p);
                let id = self.new_local(&n, t.clone());
                self.fixed.insert(id, "a `match` name");
                if t.is_heap() {
                    gone.push(id);
                }
                let from = at(TK::Field(Box::new(at(TK::Local(subject_id), &ty, p)), 1 + i), &t, p);
                code.push(TS::Set(at(TK::Local(id), &t, p), None, from));
            }
            code.extend(self.block(&arm.body));
            self.scopes.pop();
            if !gone.is_empty() {
                code.push(TS::Drop(gone));
            }
            out.push((cond, code));
        }
        let has_else = arms.last().is_some_and(|a| a.pats.is_empty());
        let missing: Vec<String> = match (&en, &ty) {
            (Some(en), _) => self.env.enums[en].iter().map(|v| v.0.clone()).filter(|n| !seen.contains(n)).collect(),
            (_, Ty::Bool) => ["true", "false"].iter().map(|s| s.to_string()).filter(|n| !seen.contains(n)).collect(),
            _ => vec!["else".into()],
        };
        if !has_else && !missing.is_empty() && ty != Ty::Bad {
            let d = Diag::new("E230", pos, format!("`match` has no case for {}", missing.join(", ")));
            self.err(d.hint("add it, or `else` for the rest"));
        }
        // From the last case to the first; the last one of a complete `match` needs no test.
        let mut rest: Vec<TS> = vec![];
        let n = out.len();
        for (i, (c, code)) in out.into_iter().enumerate().rev() {
            rest = match c {
                Some(c) if i + 1 < n => vec![TS::If(c, code, rest)],
                _ => code,
            };
        }
        v.extend(rest);
    }

    /// `xs.sort(f)`, `xs.map(f)`, `xs.filter(f)`, where `f` is `fn(x) ...` or the name of a function.
    fn each(&mut self, what: &'static str, xs: TE, src: &Expr, elem: Ty, args: &[Arg], pos: Pos) -> TE {
        let te = |k, ty| TE { k, ty, pos };
        let use_it = match what {
            "sort" => "xs.sort(to(x) x.price)",
            "map" => "xs.map(to(x) x * 2)",
            "find" => "xs.find(to(x) x > 2)",
            "any" => "xs.any(to(x) x > 2)",
            "all" => "xs.all(to(x) x > 2)",
            "count" => "xs.count(to(x) x > 2)",
            _ => "xs.filter(to(x) x > 2)",
        };
        if args.len() != 1 {
            self.err(Diag::new("E212", pos, format!("`{what}` takes one function, got {} arguments", args.len())).hint(use_it));
            return bad(pos);
        }
        if what == "sort" && !self.changeable(&xs, src) {
            return bad(pos);
        }
        let it = self.with_it(&args[0].e);
        let a = it.as_ref().unwrap_or(&args[0].e);
        self.scopes.push(HashMap::new());
        let (name, body) = match &a.k {
            EK::Lambda(names, body) => {
                if names.len() != 1 {
                    self.scopes.pop();
                    self.err(Diag::new("E212", a.pos, format!("`{what}` gives one value to its function")).hint(use_it));
                    return bad(pos);
                }
                self.check_name(&names[0].0, names[0].1);
                (names[0].0.clone(), (**body).clone())
            }
            EK::Var(f) => {
                let x = Arg { name: None, is_mut: false, e: Expr { k: EK::Var("<x>".into()), pos: a.pos, end: a.end } };
                ("<x>".into(), Expr { k: EK::Call(f.clone(), vec![x]), pos: a.pos, end: a.end })
            }
            _ => {
                self.scopes.pop();
                self.err(Diag::new("E204", a.pos, format!("`{what}` needs a function")).hint(use_it));
                return bad(pos);
            }
        };
        let id = self.new_local(&name, elem.clone());
        self.fixed.insert(id, "a parameter of `fn`");
        self.short += 1;
        let b = if ["filter", "any", "all", "count", "find"].contains(&what) { self.want(&body, &Ty::Bool, "condition") } else { self.expr(&body, None) };
        self.short -= 1;
        self.scopes.pop();
        let ty = match what {
            _ if b.ty == Ty::Bad => return bad(pos),
            "sort" if !(b.ty.is_num() || matches!(b.ty, Ty::Str | Ty::Bool)) => {
                self.err(Diag::new("E211", body.pos, format!("cannot sort by {}", b.ty)).hint("sort by a number or text"));
                return bad(pos);
            }
            "sort" => Ty::Unit,
            "map" if b.ty == Ty::Unit => {
                self.err(Diag::new("E204", body.pos, "this returns nothing").hint("use a `each` loop"));
                return bad(pos);
            }
            "map" => Ty::List(Box::new(b.ty.clone())),
            _ => xs.ty.clone(),
        };
        // These are a filter that may stop at the first one, and a look at what it found.
        let lt = xs.ty.clone();
        let found = |how, b| te(TK::Each(how, Box::new(xs.clone()), id, Box::new(b)), lt.clone());
        let many = |l| te(TK::Inline("list_len", vec![l]), Ty::I64);
        let zero = te(TK::Int(0), Ty::I64);
        match what {
            "count" => many(found("filter", b)),
            "any" => te(TK::Bin(Op::Ne, Box::new(many(found("some", b))), Box::new(zero)), Ty::Bool),
            "all" => {
                let not = te(TK::Not(Box::new(b)), Ty::Bool);
                te(TK::Bin(Op::Eq, Box::new(many(found("some", not))), Box::new(zero)), Ty::Bool)
            }
            "find" => te(TK::Inline("list_first", vec![found("some", b)]), Ty::Opt(Box::new(elem))),
            _ => te(TK::Each(what, Box::new(xs), id, Box::new(b)), ty),
        }
    }

    fn assign(&mut self, target: &Expr, ann: &Option<TX>, op: Option<Op>, value: &Expr, v: &mut Vec<TS>) {
        if let EK::Var(n) = &target.k {
            let found = self.find(n);
            let ann_ty = ann.as_ref().map(|t| {
                let mut out = vec![];
                let t = self.env.resolve(t, &mut out);
                self.out.extend(out);
                t
            });
            if found.is_some() && ann_ty.is_some() {
                self.err(Diag::new("E202", target.pos, format!("`{n}` is already defined")).hint("assign without a type"));
                return;
            }
            let fresh = found.is_none() || ann_ty.is_some();
            if fresh && op.is_some() {
                let _ = self.expr(target, None);
                return;
            }
            // The shell may give a name a new type.
            let t = if fresh {
                self.check_name(n, target.pos);
                let expect = ann_ty.clone().or(found.as_ref().map(|f| f.1.clone()));
                let t = match &ann_ty {
                    Some(a) => self.want(value, a, &format!("type of `{n}`")),
                    None => self.expr(value, expect.as_ref()),
                };
                let ty = ann_ty.clone().unwrap_or(t.ty.clone());
                let empty = matches!(value.k, EK::None) || matches!(&value.k, EK::List(v) if v.is_empty()) || matches!(&value.k, EK::Map(v) if v.is_empty());
                if ann_ty.is_none() && ty.has_bad() && empty {
                    let d = Diag::new("E209", value.pos, format!("the type of `{n}` is not clear"));
                    let is_list = matches!(value.k, EK::List(_));
                    self.err(d.hint(if is_list {
                        format!("{n}: [int] = []")
                    } else if matches!(value.k, EK::Map(_)) {
                        format!("{n}: {{text: int}} = {{}}")
                    } else { format!("{n}: int? = none") }));
                }
                if ty == Ty::Unit {
                    self.err(Diag::new("E204", value.pos, "this call returns nothing"));
                }
                let ty = if ty == Ty::Unit { Ty::Bad } else { ty };
                let k = TK::Local(self.new_local(n, ty.clone()));
                v.push(TS::Set(TE { k, ty, pos: target.pos }, None, t));
                return;
            } else {
                None::<TE>
            };
            debug_assert!(t.is_none());
        } else if ann.is_some() {
            self.err(Diag::new("E210", target.pos, "only a new variable takes a type"));
            return;
        }
        let t = self.expr(target, None);
        if t.ty == Ty::Bad {
            self.expr(value, None);
            return;
        }
        if !self.changeable(&t, target) {
            return;
        }
        let r = match op {
            None => self.want(value, &t.ty, "this value"),
            Some(o) => {
                let r = self.expr(value, Some(&t.ty));
                self.arith(o, &t, &r, target, value);
                r
            }
        };
        v.push(TS::Set(t, op, r));
    }

    /// Reports an error unless the place may be changed.
    fn changeable(&mut self, t: &TE, src: &Expr) -> bool {
        match root(t) {
            Some(TK::Local(i)) => {
                let Some(why) = self.fixed.get(i).copied() else { return true };
                let n = self.locals[*i].name.trim_matches(['<', '>']).to_string();
                let d = Diag::new("E301", src.pos, format!("`{n}` is {why} and cannot be changed"));
                let d = match self.params.iter().find(|p| p.name == n && why == "a parameter") {
                    Some(p) => {
                        let e = vec![Edit { start: p.pos, end: p.pos, text: "mut ".into() }];
                        if matches!(self.locals[*i].ty, Ty::List(_) | Ty::Struct(_) | Ty::Map(..)) {
                            d.cause("changes would not reach the caller").fix(format!("mut {n}  (callers then pass `mut` too)"), e)
                        } else {
                            d.hint(format!("copy it first: `new_{} = {n}`", n.to_lowercase()))
                        }
                    }
                    None => d.hint(format!("copy it first: `new_{} = {n}`", n.to_lowercase())),
                };
                self.err(d);
                false
            }
            Some(_) => true,
            None => {
                self.err(Diag::new("E302", src.pos, "only a variable, field or list element can be changed"));
                false
            }
        }
    }

    /// Checks `e` where a value of type `ty` is needed.
    fn want(&mut self, e: &Expr, ty: &Ty, _what: &str) -> TE {
        let t = self.expr(e, Some(ty));
        self.fit(t, ty, e)
    }

    fn fit(&mut self, t: TE, ty: &Ty, e: &Expr) -> TE {
        if t.ty == *ty || t.ty.has_bad() || ty.has_bad() {
            return t;
        }
        if let Ty::Opt(inner) = ty
            && t.ty == **inner
        {
            let pos = t.pos;
            return TE { k: TK::Some(Box::new(t)), ty: ty.clone(), pos };
        }
        let d = self.mismatch(&t.ty, ty, e);
        self.err(d);
        bad(e.pos)
    }

    fn mismatch(&self, got: &Ty, ty: &Ty, e: &Expr) -> Diag {
        let mut d = Diag::new("E204", e.pos, format!("expected {ty}, got {got}"));
        if let EK::Var(n) = &e.k {
            d = d.cause(format!("`{n}` is {got}"));
        }
        let wrap = |f: &str| {
            let edits = vec![
                Edit { start: e.pos, end: e.pos, text: format!("{f}(") },
                Edit { start: e.end, end: e.end, text: ")".into() },
            ];
            (format!("{f}(...)"), edits)
        };
        let after = |t: &str| {
            let plain = !matches!(e.k, EK::Bin(..) | EK::Neg(_) | EK::Not(_));
            let (a, b) = if plain { ("", "") } else { ("(", ")") };
            let mut v = vec![Edit { start: e.end, end: e.end, text: format!("{b}{t}") }];
            if !plain {
                v.push(Edit { start: e.pos, end: e.pos, text: a.into() });
            }
            (t.trim().to_string(), v)
        };
        let zero = |t: &Ty| match t {
            Ty::I64 | Ty::U64 => Some("0"),
            Ty::F64 => Some("0.0"),
            Ty::Str => Some("\"\""),
            Ty::Bool => Some("false"),
            Ty::List(_) => Some("[]"),
            _ => None,
        };
        let (label, edits) = match (got, ty) {
            (a, b) if a.is_num() && b.is_num() => wrap(&b.to_string()),
            (_, Ty::Str) if !matches!(got, Ty::Unit) => wrap("text"),
            (Ty::Str, Ty::I64 | Ty::F64) => {
                let f = if *ty == Ty::I64 { "parse_int" } else { "parse_num" };
                let (_, mut v) = wrap(f);
                v[1].text += if *ty == Ty::I64 { " ?? 0" } else { " ?? 0.0" };
                (format!("{f}(...) ?? 0"), v)
            }
            (Ty::Opt(a), b) if **a == *b && zero(b).is_some() => after(&format!(" ?? {}", zero(b).unwrap())),
            (Ty::Opt(a), b) if **a == *b => return d.hint("unwrap it: `if let x = ...`"),
            (Ty::I64 | Ty::U64, Ty::Bool) => after(" != 0"),
            _ => return d,
        };
        d.fix(label, edits)
    }

    /// Two operands that should share a type; a literal takes the other side's type.
    fn pair(&mut self, a: &Expr, b: &Expr, expect: Option<&Ty>) -> (TE, TE) {
        fn literal(e: &Expr) -> bool {
            match &e.k {
                EK::Int(_) | EK::None | EK::List(_) => true,
                EK::Neg(e) => literal(e),
                EK::Bin(_, a, b) => literal(a) && literal(b),
                _ => false,
            }
        }
        if literal(a) && !literal(b) {
            let r = self.expr(b, expect);
            let l = self.expr(a, Some(&r.ty));
            (l, r)
        } else {
            let l = self.expr(a, expect);
            let t = l.ty.clone();
            let r = self.expr(b, Some(&t));
            (l, r)
        }
    }

    /// Checks `a op b` for arithmetic and returns the result type.
    fn arith(&mut self, op: Op, a: &TE, b: &TE, ea: &Expr, eb: &Expr) -> Ty {
        if a.ty.has_bad() || b.ty.has_bad() {
            return if a.ty.has_bad() { b.ty.clone() } else { a.ty.clone() };
        }
        if op.is_bits() {
            if a.ty == b.ty && a.ty.is_int() {
                return a.ty.clone();
            }
            if !(a.ty.is_int() && b.ty.is_int()) {
                self.err(Diag::new("E211", ea.pos, format!("`{}` works on the bits of int and uint, not {} and {}", op.text(), a.ty, b.ty)));
                return Ty::Bad;
            }
        }
        if op == Op::Add && a.ty == b.ty && matches!(a.ty, Ty::List(_)) {
            return a.ty.clone();
        }
        if a.ty == b.ty && (a.ty.is_num() || (op == Op::Add && a.ty == Ty::Str)) {
            return a.ty.clone();
        }
        let d = if op == Op::Add && a.ty == Ty::Str {
            self.mismatch(&b.ty, &Ty::Str, eb)
        } else if op == Op::Add && b.ty == Ty::Str {
            self.mismatch(&a.ty, &Ty::Str, ea)
        } else if a.ty.is_num() && b.ty.is_num() {
            // Convert toward the float, or toward the left side.
            if b.ty == Ty::F64 { self.mismatch(&a.ty, &Ty::F64, ea) } else { self.mismatch(&b.ty, &a.ty, eb) }
        } else if a.ty.is_num() {
            self.mismatch(&b.ty, &a.ty, eb)
        } else if b.ty.is_num() {
            self.mismatch(&a.ty, &b.ty, ea)
        } else {
            let d = Diag::new("E211", ea.pos, format!("`{}` does not work on {} and {}", op.text(), a.ty, b.ty));
            if matches!(a.ty, Ty::List(_)) { d.hint("`+` joins two lists; `.push(x)` adds one value") } else { d }
        };
        self.err(d);
        Ty::Bad
    }

    fn unknown(&mut self, code: &'static str, what: &str, n: &str, p: Pos, all: Vec<String>) -> TE {
        let d = Diag::new(code, p, format!("unknown {what} `{n}`"));
        let end = Pos { col: p.col + n.chars().count() as u32, ..p };
        let d = match closest(n, all.iter().map(|s| s.as_str())) {
            Some(m) => d.replace(p, end, m),
            None => {
                let mut d = d;
                d.pending = what == "function";
                if what == "function"
                    && let Some(m) = crate::packages::has(n)
                {
                    d.hint(format!("the library has it: write `use {m}` at the top"))
                } else if what == "function" {
                    d.hint("define it, or see `kin learn functions`")
                } else {
                    d
                }
            }
        };
        self.err(d);
        bad(p)
    }

    fn call_args(&mut self, name: &str, params: &[Ty], args: &[Arg], pos: Pos) -> Vec<TE> {
        if args.len() != params.len() {
            let want = params.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ");
            self.err(Diag::new("E212", pos, format!("`{name}` takes {} arguments, got {}", params.len(), args.len())).hint(format!("{name}({want})")));
        }
        for a in args {
            if a.is_mut {
                self.err(Diag::new("E213", a.e.pos, format!("`{name}` does not change its arguments")).hint("remove `mut`"));
            }
        }
        let loose = std::mem::take(&mut self.loose);
        args.iter().enumerate().map(|(i, a)| match params.get(i) {
            Some(Ty::F64) if loose => {
                let t = self.expr(&a.e, Some(&Ty::F64));
                let (name, pos) = (if t.ty == Ty::I64 { "i2f" } else { "u2f" }, t.pos);
                if !matches!(t.ty, Ty::I64 | Ty::U64) {
                    return self.fit(t, &Ty::F64, &a.e);
                }
                let p = TE { k: TK::Int(pack(pos)), ty: Ty::I64, pos };
                TE { k: TK::Inline(name, vec![t, p]), ty: Ty::F64, pos }
            }
            Some(t) => self.want(&a.e, t, "argument"),
            None => self.expr(&a.e, None),
        }).collect()
    }

    fn rt(&mut self, name: &'static str, mut args: Vec<TE>, ty: Ty, pos: Pos) -> TE {
        let sym = name.trim_end_matches('!');
        if sym != name {
            args.push(TE { k: TK::Int(pack(pos)), ty: Ty::I64, pos });
        }
        TE { k: TK::Rt(sym, args), ty, pos }
    }

    fn expr(&mut self, e: &Expr, expect: Option<&Ty>) -> TE {
        let pos = e.pos;
        let te = |k, ty| TE { k, ty, pos };
        // `T?` contexts pass `T` on to literals.
        let inner = match expect {
            Some(Ty::Opt(t)) => Some(&**t),
            o => o,
        };
        if let Some(Ty::Fn(ps, _)) = inner
            && ps.len() == 1
            && let Some(l) = self.with_it(e)
        {
            return self.expr(&l, expect);
        }
        match &e.k {
            EK::Int(n) => match inner {
                Some(Ty::F64) => te(TK::Float(*n as f64), Ty::F64),
                Some(Ty::U64) => te(TK::Int(*n as i64), Ty::U64),
                _ => {
                    if *n > i64::MAX as u64 {
                        self.err(Diag::new("E214", pos, "integer does not fit in int").hint("use uint"));
                    }
                    te(TK::Int(*n as i64), Ty::I64)
                }
            },
            EK::Float(n) => te(TK::Float(*n), Ty::F64),
            EK::Bool(b) => te(TK::Bool(*b), Ty::Bool),
            EK::None => match expect {
                Some(t @ Ty::Opt(_)) => te(TK::None, t.clone()),
                _ => te(TK::None, Ty::Opt(Box::new(Ty::Bad))),
            },
            EK::Str(parts) => {
                let mut v = vec![];
                for p in parts {
                    match p {
                        SPart::Lit(s) => v.push(te(TK::Str(s.clone()), Ty::Str)),
                        SPart::Expr(x, prec) => {
                            let t = self.expr(x, None);
                            if t.ty == Ty::Unit {
                                self.err(Diag::new("E204", x.pos, "this call returns nothing"));
                            }
                            if prec.is_some() && t.ty != Ty::F64 && t.ty != Ty::Bad {
                                self.err(Diag::new("E204", x.pos, format!("`:.N` needs num, got {}", t.ty)));
                            }
                            v.push(self.to_str(t, *prec));
                        }
                    }
                }
                if v.len() == 1 { v.pop().unwrap() } else { te(TK::Concat(v), Ty::Str) }
            }
            EK::Var(n) => {
                if let Some((k, ty)) = self.find(n) {
                    return te(k, ty);
                }
                if let Some(t) = self.env.built.get(n) {
                    if self.fn_name.is_empty() {
                        return t.clone();
                    }
                    // A hidden local, which the function fills when it starts.
                    let id = match self.used.iter().find(|u| u.0 == *n) {
                        Some(u) => u.1,
                        None => {
                            let id = self.locals.len();
                            self.locals.push(Local { name: format!("<{n}>"), ty: t.ty.clone(), is_mut_param: false });
                            self.fixed.insert(id, "a constant");
                            self.used.push((n.clone(), id));
                            id
                        }
                    };
                    return te(TK::Local(id), t.ty.clone());
                }
                if let Some((k, _)) = self.env.consts.get(n).cloned() {
                    return self.expr(&Expr { k, pos, end: e.end }, expect);
                }
                let wants_fn = matches!(inner, Some(Ty::Fn(..)) | None);
                if let Some(any) = self.env.any.get(n).filter(|_| wants_fn) {
                    let (sig, mut m) = (&self.env.fns[&any.name], HashMap::new());
                    let ty = Ty::Fn(sig.params.iter().map(|p| p.1.clone()).collect(), Box::new(sig.ret.clone()));
                    if let Some(t) = inner {
                        ty.learn(t, &mut m);
                    }
                    let ty = ty.with(&m);
                    if ty.has_any() || sig.params.iter().any(|p| p.2) {
                        self.err(Diag::new("E235", pos, format!("it is not clear for which types `{n}` is used here")).hint(format!("`to(x: int) {n}(x)`")));
                        return bad(pos);
                    }
                    let mut types: Vec<(String, Ty)> = m.into_iter().collect();
                    types.sort_by(|a, b| a.0.cmp(&b.0));
                    let name = format!("{n}<{}>", types.iter().map(|t| t.1.to_string()).collect::<Vec<_>>().join(", "));
                    self.needs.push(Need { name: name.clone(), of: n.clone(), types, pos });
                    return te(TK::FnRef(name), ty);
                }
                if let Some(sig) = self.env.fns.get(n).filter(|_| wants_fn) {
                    if let Some(p) = sig.params.iter().find(|p| p.2) {
                        let d = Diag::new("E215", pos, format!("`{n}` changes `{}`, so it cannot be used as a value", p.0));
                        self.err(d.hint("return the new value instead"));
                        return bad(pos);
                    }
                    let ty = Ty::Fn(sig.params.iter().map(|p| p.1.clone()).collect(), Box::new(sig.ret.clone()));
                    return te(TK::FnRef(n.clone()), ty);
                }
                if !self.env.fns.contains_key(n) && !known(n) && let Some(c) = self.variant(n, pos, None, inner) {
                    return self.make_case(c, &[], pos);
                }
                if self.env.fns.contains_key(n) || known(n) {
                    self.err(Diag::new("E215", pos, format!("`{n}` is a function")).replace(e.end, e.end, "()"));
                    return bad(pos);
                }
                let mut all: Vec<String> = self.scopes.iter().flat_map(|s| s.keys().cloned()).collect();
                all.extend(self.env.consts.keys().cloned());
                let ended = self.locals.iter().any(|l| l.name == *n);
                let t = self.unknown("E216", "name", n, pos, all);
                if ended {
                    let d = self.out.last_mut().unwrap();
                    d.fix = None;
                    d.cause = Some(format!("`{n}` was created in an inner block that has ended"));
                    d.hint = Some(format!("give `{n}` a value before that block"));
                }
                t
            }
            EK::List(items) => {
                let mut want = match inner {
                    Some(Ty::List(t)) if **t != Ty::Bad => Some((**t).clone()),
                    _ => None,
                };
                if want.is_none() && matches!(items.first(), Some(f) if matches!(f.k, EK::Int(_) | EK::Neg(_)))
                    && items.iter().any(|x| matches!(x.k, EK::Float(_)))
                {
                    want = Some(Ty::F64);
                }
                let mut v = vec![];
                for x in items {
                    let t = match &want {
                        Some(w) => self.want(x, &w.clone(), "list element"),
                        None => self.expr(x, None),
                    };
                    if want.is_none() {
                        want = Some(t.ty.clone());
                    }
                    v.push(t);
                }
                if want == Some(Ty::Unit) {
                    self.err(Diag::new("E204", pos, "this call returns nothing"));
                    return bad(pos);
                }
                te(TK::List(v), Ty::List(Box::new(want.unwrap_or(Ty::Bad))))
            }
            EK::Map(items) => {
                let (mut kt, mut vt) = match inner {
                    Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                let mut out = vec![];
                for (k, v) in items {
                    for (e, t) in [(k, &mut kt), (v, &mut vt)] {
                        let x = match &*t {
                            Some(w) if *w != Ty::Bad => self.want(e, &w.clone(), "map entry"),
                            _ => self.expr(e, None),
                        };
                        if t.is_none() {
                            *t = Some(x.ty.clone());
                        }
                        out.push(x);
                    }
                }
                let (kt, vt) = (kt.unwrap_or(Ty::Bad), vt.unwrap_or(Ty::Bad));
                if vt == Ty::Unit {
                    self.err(Diag::new("E204", pos, "this call returns nothing"));
                    return bad(pos);
                }
                if !key_ok(&kt) && kt != Ty::Bad {
                    self.err(Diag::new("E225", pos, format!("{kt} cannot be a map key")).hint("keys are text, int, uint or flag"));
                    return bad(pos);
                }
                te(TK::Map(out), Ty::Map(Box::new(kt), Box::new(vt)))
            }
            EK::Fill(x, n) => {
                let w = match inner {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                let x = match &w {
                    Some(w) => self.want(x, w, "list element"),
                    None => self.expr(x, None),
                };
                let n = self.want(n, &Ty::I64, "length");
                let ty = Ty::List(Box::new(w.unwrap_or(x.ty.clone())));
                te(TK::Fill(Box::new(x), Box::new(n)), ty)
            }
            EK::Neg(x) => {
                if let EK::Int(n) = x.k {
                    if inner == Some(&Ty::F64) {
                        return te(TK::Float(-(n as f64)), Ty::F64);
                    }
                    if n > 1 << 63 {
                        self.err(Diag::new("E214", pos, "integer does not fit in int"));
                    }
                    return te(TK::Int((n as i64).wrapping_neg()), Ty::I64);
                }
                let t = self.expr(x, expect);
                match t.ty {
                    Ty::I64 | Ty::F64 | Ty::Bad => {}
                    _ => {
                        self.err(Diag::new("E211", pos, format!("`-` does not work on {}", t.ty)));
                        return bad(pos);
                    }
                }
                let ty = t.ty.clone();
                te(TK::Neg(Box::new(t)), ty)
            }
            EK::Not(x) => {
                let t = self.want(x, &Ty::Bool, "condition");
                te(TK::Not(Box::new(t)), Ty::Bool)
            }
            EK::Bin(op @ (Op::And | Op::Or), a, b) => {
                let a = self.want(a, &Ty::Bool, "condition");
                let b = self.want(b, &Ty::Bool, "condition");
                te(TK::Bin(*op, Box::new(a), Box::new(b)), Ty::Bool)
            }
            EK::Pick(c, a, b) => {
                let c = self.want(c, &Ty::Bool, "condition");
                let (l, r) = match expect {
                    Some(t) if !t.has_bad() && *t != Ty::Unit => (self.want(a, t, "value"), self.want(b, t, "value")),
                    _ if matches!(b.k, EK::None) || matches!(a.k, EK::None) => {
                        let some = self.expr(if matches!(b.k, EK::None) { a } else { b }, None);
                        let t = if matches!(some.ty, Ty::Opt(_) | Ty::Bad) { some.ty } else { Ty::Opt(Box::new(some.ty)) };
                        if t == Ty::Bad {
                            return bad(pos);
                        }
                        (self.want(a, &t, "value"), self.want(b, &t, "value"))
                    }
                    _ => self.pair(a, b, None),
                };
                if l.ty == Ty::Bad || r.ty == Ty::Bad {
                    return bad(pos);
                }
                let (l, r) = match (l.ty.clone(), r.ty.clone()) {
                    (Ty::Opt(t), o) if *t == o => {
                        let ty = l.ty.clone();
                        (l, self.fit(r, &ty, b))
                    }
                    (o, Ty::Opt(t)) if *t == o => {
                        let ty = r.ty.clone();
                        (self.fit(l, &ty, a), r)
                    }
                    _ => (l, r),
                };
                if l.ty != r.ty {
                    let d = self.mismatch(&r.ty, &l.ty, b);
                    self.err(d);
                    return bad(pos);
                }
                if l.ty == Ty::Unit {
                    self.err(Diag::new("E204", pos, "`? :` gives a value; for two actions use `if` and `else`"));
                    return bad(pos);
                }
                let ty = l.ty.clone();
                te(TK::Pick(Box::new(c), Box::new(l), Box::new(r)), ty)
            }
            EK::Bin(Op::Else, a, b) => {
                let l = self.expr(a, None);
                match l.ty.clone() {
                    Ty::Opt(t) => {
                        let r = self.want(b, &t, "default");
                        te(TK::Bin(Op::Else, Box::new(l), Box::new(r)), *t)
                    }
                    Ty::Bad => bad(pos),
                    t => {
                        let d = Diag::new("E204", pos, format!("`??` needs an optional on the left, got {t}"));
                        self.err(d.replace(a.end, b.end, ""));
                        bad(pos)
                    }
                }
            }
            EK::Bin(op, a, b) if op.is_cmp() => {
                let (l, r) = self.pair(a, b, None);
                if l.ty == Ty::Bad || r.ty == Ty::Bad {
                    return te(TK::Bool(false), Ty::Bool);
                }
                let eq = matches!(op, Op::Eq | Op::Ne);
                // `x == 5` where x is optional.
                let (l, r) = match (&l.ty, &r.ty) {
                    (Ty::Opt(t), o) if eq && **t == *o => {
                        let ty = l.ty.clone();
                        let r = self.fit(r, &ty, b);
                        (l, r)
                    }
                    (o, Ty::Opt(t)) if eq && **t == *o => {
                        let ty = r.ty.clone();
                        (self.fit(l, &ty, a), r)
                    }
                    _ => (l, r),
                };
                let same = l.ty == r.ty || (l.ty.has_bad() || r.ty.has_bad()) && std::mem::discriminant(&l.ty) == std::mem::discriminant(&r.ty);
                if !same {
                    let d = if matches!(b.k, EK::None) || matches!(a.k, EK::None) {
                        Diag::new("E204", pos, "this value is never `none`")
                    } else if r.ty == Ty::F64 && l.ty.is_num() || matches!(r.ty, Ty::Opt(_)) == false && matches!(l.ty, Ty::Opt(_)) {
                        self.mismatch(&l.ty, &r.ty, a)
                    } else {
                        self.mismatch(&r.ty, &l.ty, b)
                    };
                    self.err(d);
                } else if !eq && !(l.ty.is_num() || l.ty == Ty::Str) {
                    self.err(Diag::new("E211", pos, format!("`{}` does not work on {}", op.text(), l.ty)));
                }
                te(TK::Bin(*op, Box::new(l), Box::new(r)), Ty::Bool)
            }
            EK::Bin(op, a, b) => {
                let (l, r) = self.pair(a, b, inner);
                let ty = self.arith(*op, &l, &r, a, b);
                te(TK::Bin(*op, Box::new(l), Box::new(r)), ty)
            }
            EK::Index(b, i) => {
                let b2 = self.expr(b, None);
                if let Ty::Map(k, v) = b2.ty.clone() {
                    let i = self.want(i, &k, "key");
                    return te(TK::Index(Box::new(b2), Box::new(i)), *v);
                }
                let i2 = self.expr(i, Some(&Ty::I64));
                if !i2.ty.is_int() && i2.ty != Ty::Bad {
                    let d = self.mismatch(&i2.ty, &Ty::I64, i);
                    self.err(d);
                }
                match b2.ty.clone() {
                    Ty::List(t) => te(TK::Index(Box::new(b2), Box::new(i2)), *t),
                    Ty::Bad => bad(pos),
                    Ty::Str => {
                        self.err(Diag::new("E217", pos, "a text cannot be indexed").hint("make a list once, before the loop: `cs = text.chars()`, then `cs[i]`"));
                        bad(pos)
                    }
                    t => {
                        self.err(Diag::new("E217", pos, format!("{t} cannot be indexed")));
                        bad(pos)
                    }
                }
            }
            EK::Field(b, n, _) if matches!(&b.k, EK::Var(m) if self.env.modules.contains(m) && self.find(m).is_none()) => {
                self.expr(&Expr { k: EK::Var(n.clone()), pos, end: e.end }, expect)
            }
            EK::Lambda(names, body) => self.lambda(names, body, pos, inner),
            EK::Tuple(xs) => {
                let Some(Ty::Struct(s)) = inner.filter(|t| matches!(t, Ty::Struct(s) if s.starts_with('('))) else {
                    self.err(Diag::new("E204", pos, "only one value fits here").hint("a function with several results is `to f() -> (int, text)`"));
                    return bad(pos);
                };
                let fs = self.env.structs[s].clone();
                if fs.len() != xs.len() {
                    self.err(Diag::new("E204", pos, format!("expected {} values, got {}", fs.len(), xs.len())));
                    return bad(pos);
                }
                let v = xs.iter().zip(&fs).map(|(x, f)| self.want(x, &f.1, "result")).collect();
                te(TK::Struct(v), Ty::Struct(s.clone()))
            }
            EK::Field(b, n, np) if matches!(&b.k, EK::Var(m) if self.env.enums.contains_key(m)) => {
                let EK::Var(m) = &b.k else { unreachable!() };
                match self.variant(n, *np, Some(m), None) {
                    Some(c) => self.make_case(c, &[], pos),
                    None => bad(pos),
                }
            }
            EK::Try(x) => {
                let t = self.expr(x, None);
                let inner = match &t.ty {
                    Ty::Opt(t) => (**t).clone(),
                    Ty::Bad => return bad(pos),
                    o => {
                        let d = Diag::new("E204", pos, format!("`?` needs an optional, got {o}"));
                        self.err(d.hint("the value is always there; leave `?` out"));
                        return bad(pos);
                    }
                };
                let top = self.fn_name == "main" || self.fn_name.starts_with("test ");
                if self.short > 0 || !top && !matches!(self.ret, Ty::Opt(_) | Ty::Bad) {
                    let d = if self.short > 0 || self.fn_name.starts_with("<fn ") {
                        Diag::new("E236", pos, "`?` cannot end a short function").hint("`??` gives another value; or use a loop")
                    } else {
                        let r = if self.ret == Ty::Unit { "flag?".into() } else { format!("{}?", self.ret) };
                        Diag::new("E236", pos, format!("`?` ends `{}` with `none`, but it gives {}", self.fn_name, self.ret)).hint(format!("make it `-> {r}`, or use `??` or `if let`"))
                    };
                    self.err(d);
                    return bad(pos);
                }
                self.tries = true;
                te(TK::Try(Box::new(t)), inner)
            }
            EK::Apply(f, args) => {
                let t = self.expr(f, None);
                match t.ty.clone() {
                    Ty::Fn(ps, ret) => {
                        let a = self.call_args("this function", &ps, args, pos);
                        te(TK::CallPtr(Box::new(t), a), *ret)
                    }
                    Ty::Bad => bad(pos),
                    o => {
                        self.err(Diag::new("E219", pos, format!("only a function can be called, not {o}")));
                        bad(pos)
                    }
                }
            }
            EK::Field(b, n, np) => {
                let whole = b;
                let b = self.expr(b, None);
                // `xs.len` is `xs.len()`; a field of a thing with this name comes first.
                let method = match &b.ty {
                    Ty::Bad => false,
                    Ty::Struct(s) => self.env.structs.get(s).is_some_and(|f| f.iter().all(|f| f.0 != *n)) && (self.env.fns.contains_key(n) || BUILTINS.iter().any(|b| b.0 == format!("{s}.{n}"))),
                    Ty::Str => n == "empty" || STR_METHODS.iter().any(|m| m.0 == n) || self.env.fns.contains_key(n),
                    Ty::List(_) => n == "empty" || LIST_METHODS.contains(&n.as_str()) || self.env.fns.contains_key(n),
                    Ty::Map(..) => n == "empty" || MAP_METHODS.contains(&n.as_str()) || self.env.fns.contains_key(n),
                    Ty::Task(_) => TASK_METHODS.contains(&n.as_str()) || self.env.fns.contains_key(n),
                    _ => self.env.fns.contains_key(n),
                };
                if method {
                    return self.method(whole, n, *np, &[], e);
                }
                match &b.ty {
                    Ty::Struct(s) => {
                        let fs = self.env.structs.get(s).cloned().unwrap_or_default();
                        if let Some(i) = fs.iter().position(|f| f.0 == *n) {
                            let ty = fs[i].1.clone();
                            return te(TK::Field(Box::new(b), i), ty);
                        }
                        let all: Vec<String> = fs.iter().map(|f| f.0.clone()).collect();
                        let list = all.join(", ");
                        let t = self.unknown("E218", "field", n, *np, all);
                        let d = self.out.last_mut().unwrap();
                        if d.fix.is_none() {
                            d.hint = Some(format!("{s} has: {list}"));
                        }
                        t
                    }
                    Ty::Bad => bad(pos),
                    Ty::List(_) | Ty::Str if n == "length" || n == "size" => {
                        self.err(Diag::new("E218", *np, format!("`{n}` is a method")).replace(*np, e.end, "len"));
                        bad(pos)
                    }
                    t => {
                        let d = Diag::new("E218", *np, format!("{t} has no field `{n}`"));
                        let d = if matches!(t, Ty::Opt(_)) { d.hint("unwrap it: `if let x = ...`") } else { d };
                        self.err(d);
                        bad(pos)
                    }
                }
            }
            EK::Call(n, args) => self.call(n, args, e, expect),
            EK::Method(b, n, np, args) if matches!(&b.k, EK::Var(m) if self.env.enums.contains_key(m)) => {
                let EK::Var(m) = &b.k else { unreachable!() };
                match self.variant(n, *np, Some(m), None) {
                    Some(c) => self.make_case(c, args, pos),
                    None => bad(pos),
                }
            }
            EK::Method(b, n, np, args) => {
                // `shapes.area(x)` is the same as `area(x)`.
                if matches!(&b.k, EK::Var(m) if self.env.modules.contains(m) && self.find(m).is_none()) {
                    return self.call(n, args, &Expr { k: EK::None, pos: *np, end: e.end }, expect);
                }
                // `app` is the first name of `kui`.
                let first = matches!(&b.k, EK::Var(m) if m == "app" && self.find(m).is_none()).then(|| EK::Var("kui".into()));
                if let EK::Var(m) = first.as_ref().unwrap_or(&b.k)
                    && MODULES.contains(&m.as_str())
                    && self.find(m).is_none()
                {
                    if m == "json" && (n == "write" || n == "read") {
                        return self.json(n, args, pos, expect);
                    }
                    let full = format!("{m}.{n}");
                    let start = format!("{m}.");
                    let Some(b) = BUILTINS.iter().find(|b| b.0 == full) else {
                        let all = BUILTINS.iter().filter_map(|b| b.0.strip_prefix(start.as_str())).map(String::from).collect();
                        let t = self.unknown("E219", &format!("{m} function"), n, *np, all);
                        let d = self.out.last_mut().unwrap();
                        if d.fix.is_none() {
                            d.hint = Some(format!("see `kin learn {m}`"));
                        }
                        return t;
                    };
                    if full == "kui.move" && args.len() == 3 {
                        let t = self.expr(&args[0].e, None);
                        if t.ty != Ty::F64 {
                            if t.ty != Ty::Bad {
                                let d = Diag::new("E204", args[0].e.pos, format!("`animate` needs an num variable, got {}", t.ty));
                                self.err(d.hint("start it as `x = 0.0` and draw with `int(x)`"));
                            }
                            return te(TK::Float(0.0), Ty::Bad);
                        }
                    }
                    let (mark, loose) = (self.out.len(), ["draw", "shell", "kui", "world"].contains(&m.as_str()));
                    self.loose = loose;
                    let a = self.call_args(b.0, &sig_tys(b.1), args, pos);
                    // So can a style.
                    if ["kui", "web", "world"].contains(&m.as_str()) && self.out.len() == mark {
                        let lit = |i: usize| match a.get(i).map(|t| &t.k) {
                            Some(TK::Str(t)) => Some(t.to_string()),
                            _ => None,
                        };
                        let mut bad = vec![];
                        if n == "style" {
                            bad.extend(lit(0).and_then(|t| kinrt::style::bad_part(&t)).map(|e| (0, e)));
                            bad.extend(lit(1).and_then(|t| kinrt::style::parse(&t).err()).map(|e| (1, e)));
                        } else if n == "motion" {
                            bad.extend(lit(0).and_then(|t| kinrt::motion::parse(&t).err()).map(|e| (0, e)));
                        } else if m == "world" {
                            if n == "add" {
                                bad.extend(lit(0).and_then(|t| kinrt::scene::solid::parse(&t).err()).map(|e| (0, e)));
                            }
                        } else if n == "box" {
                            bad.extend(lit(0).and_then(|t| kinrt::style::parse(&t).err()).map(|e| (0, e)));
                        }
                        for (i, e) in bad {
                            let hint = if n == "add" { "write it like `ball 0.7 blue shine 0.5`" } else if n == "motion" { "write it like `rise 500 each 80 over lift`" } else { "write it like `white on blue round 10 border gray pad 20`" };
                            self.err(Diag::new("E234", args[i].e.pos, e).hint(hint));
                        }
                    }
                    // A color that is written out can be checked here.
                    if (m == "draw" || m == "shell" && n == "icon") && self.out.len() == mark {
                        let at = match n.as_str() {
                            _ if m == "shell" => usize::MAX,
                            "icon" => 3,
                            "save" | "path" | "picture" | "open" | "open_bare" | "title" | "held" | "pointer" => usize::MAX,
                            _ if b.1.ends_with("text") => a.len() - 1,
                            _ => usize::MAX,
                        };
                        let paths: &[TE] = match a.iter().rev().nth((m == "shell") as usize).map(|t| &t.k) {
                            Some(TK::List(v)) if n == "icon" => v,
                            Some(TK::Str(_)) if n == "path" => &a[..],
                            _ => &[],
                        };
                        for p in paths {
                            if let TK::Str(t) = &p.k
                                && let (_, Some((i, what))) = kinrt::draw::svg_path(t)
                            {
                                // One letter for the quotation mark.
                                let at = Pos { col: p.pos.col + 1 + i as u32, ..p.pos };
                                self.err(Diag::new("E229", at, what).hint("write it like `d` in SVG: M x y, l dx dy, h, v, c, a, z"));
                            }
                        }
                        if let (Some(TE { k: TK::Str(t), .. }), Some(x)) = (a.get(at), args.get(at))
                            && let Some(w) = kinrt::draw::bad_word(t)
                        {
                            let d = Diag::new("E228", x.e.pos, format!("`{w}` is not a color"));
                            let all = kinrt::draw::COLORS.iter().map(|c| c.0);
                            self.err(match closest(w, all) {
                                Some(c) => d.hint(format!("did you mean `{c}`? a color is a name or \"#rrggbb\"")),
                                None => d.hint("a color is a name like \"red\" or \"#rrggbb\""),
                            });
                        }
                    }
                    return self.rt(b.3, a, sig_ty(b.2), pos);
                }
                self.method(b, n, *np, args, e)
            }
        }
    }

    fn to_str(&self, t: TE, prec: Option<u8>) -> TE {
        if t.ty == Ty::Str {
            return t;
        }
        let pos = t.pos;
        TE { k: TK::ToStr(Box::new(t), prec, false), ty: Ty::Str, pos }
    }

    fn call(&mut self, n: &str, args: &[Arg], e: &Expr, expect: Option<&Ty>) -> TE {
        let pos = e.pos;
        let ready = self.ready.take();
        let te = |k, ty| TE { k, ty, pos };
        if let Some(fs) = self.env.structs.get(n).cloned() {
            let mut slots: Vec<Option<TE>> = fs.iter().map(|_| None).collect();
            for a in args {
                // `Point(x, y)` is `Point(x: x, y: y)`.
                let same = match &a.e.k {
                    EK::Var(v) if a.name.is_none() && fs.iter().any(|f| f.0 == *v) => Some((v.clone(), a.e.pos)),
                    _ => None,
                };
                let Some((name, np)) = a.name.as_ref().or(same.as_ref()) else {
                    let usage = fs.iter().map(|f| format!("{}: ...", f.0)).collect::<Vec<_>>().join(", ");
                    let i = slots.iter().position(|s| s.is_none());
                    let d = Diag::new("E220", a.e.pos, format!("fields of `{n}` need names"));
                    self.err(match i {
                        Some(i) if args.len() == fs.len() => d.replace(a.e.pos, a.e.pos, format!("{}: ", fs[i].0)),
                        _ => d.hint(format!("{n}({usage})")),
                    });
                    if let Some(i) = i {
                        slots[i] = Some(bad(pos));
                    }
                    continue;
                };
                match fs.iter().position(|f| f.0 == *name) {
                    Some(i) => {
                        if slots[i].is_some() {
                            self.err(Diag::new("E220", *np, format!("field `{name}` is set twice")));
                        }
                        slots[i] = Some(self.want(&a.e, &fs[i].1, "field"));
                    }
                    None => {
                        self.unknown("E218", "field", name, *np, fs.iter().map(|f| f.0.clone()).collect());
                    }
                }
            }
            if let Some(d) = self.env.defaults.get(n) {
                for (i, d) in d.iter().enumerate() {
                    if let (None, Some(d)) = (&slots[i], d) {
                        slots[i] = Some(self.want(d, &fs[i].1, "default"));
                    }
                }
            }
            let missing: Vec<&str> = fs.iter().zip(&slots).filter(|x| x.1.is_none()).map(|x| x.0.0.as_str()).collect();
            if !missing.is_empty() && args.iter().all(|a| a.name.is_some() || matches!(&a.e.k, EK::Var(v) if fs.iter().any(|f| f.0 == *v))) {
                self.err(Diag::new("E220", pos, format!("`{n}` needs {}", missing.join(", "))));
            }
            let v = slots.into_iter().map(|s| s.unwrap_or(bad(pos))).collect();
            return te(TK::Struct(v), Ty::Struct(n.into()));
        }
        if n == "bg"
            && let [Arg { e: Expr { k: EK::Lambda(v, body), pos: p, .. }, .. }] = args
            && v.is_empty()
        {
            let f = self.lambda(&[], body, *p, None);
            let Ty::Fn(_, r) = f.ty.clone() else { return bad(pos) };
            return te(TK::Inline("bg", vec![f]), Ty::Task(r));
        }
        if let Some((k, Ty::Fn(ps, ret))) = self.find(n) {
            let a = self.call_args(n, &ps, args, pos);
            let f = te(k, Ty::Fn(ps, ret.clone()));
            return te(TK::CallPtr(Box::new(f), a), *ret);
        }
        if !self.env.fns.contains_key(n) && !known(n) && !BUILTINS.iter().any(|b| b.0 == n) && let Some(c) = self.variant(n, pos, None, expect) {
            return self.make_case(c, args, pos);
        }
        for a in args {
            if let Some((_, np)) = &a.name
                && known(n)
                && !(n == "icon" && a.name.as_ref().unwrap().0 == "size")
            {
                self.err(Diag::new("E220", *np, "built-in functions take no names").replace(*np, a.e.pos, ""));
                return bad(pos);
            }
        }
        if self.env.any.contains_key(n) {
            return self.call_any(n, args, e, expect, ready);
        }
        self.expect = expect.cloned();
        let sig = self.env.fns.get(n).cloned();
        self.call_fn(n, n, sig, args, e, ready)
    }

    /// Whether a type fits one with letters.
    fn real(&self, any: &Ty, t: &Ty) -> bool {
        let mut m = HashMap::new();
        any.learn(t, &mut m);
        let w = any.with(&m);
        w == *t || matches!(&w, Ty::Opt(x) if **x == *t)
    }

    /// Looks at the arguments to find the types, then calls the function made for them.
    fn call_any(&mut self, n: &str, args: &[Arg], e: &Expr, expect: Option<&Ty>, ready: Option<TE>) -> TE {
        let pos = e.pos;
        let sig = self.env.fns[n].clone();
        let mut m: HashMap<String, Ty> = HashMap::new();
        // Two rounds: a function without a name may need what a later argument tells.
        let before = (self.locals.len(), self.inner.len(), self.needs.len(), self.used.len());
        for round in 0..2 {
            for (i, a) in args.iter().enumerate() {
                let at = match &a.name {
                    Some((name, _)) => sig.params.iter().position(|p| p.0 == *name),
                    None => Some(i),
                };
                let Some(p) = at.and_then(|i| sig.params.get(i)) else { continue };
                let want = p.1.with(&m);
                if !want.has_any() {
                    continue;
                }
                let errors = self.out.len();
                let t = match &ready {
                    Some(t) if i == 0 => t.ty.clone(),
                    _ => self.expr(&a.e, Some(&want).filter(|t| matches!(t, Ty::Fn(..)))).ty,
                };
                self.locals.truncate(before.0);
                self.inner.truncate(before.1);
                self.needs.truncate(before.2);
                self.used.truncate(before.3);
                if self.out.len() > errors {
                    if round == 1 {
                        return bad(pos);
                    }
                    self.out.truncate(errors);
                    continue;
                }
                p.1.learn(&t, &mut m);
            }
        }
        if let Some(t) = expect {
            sig.ret.learn(t, &mut m);
        }
        let mut ls = vec![];
        self.env.any[n].params.iter().for_each(|p| letters(&p.ty, &mut ls));
        ls.retain(|l| sig.params.iter().any(|p| p.1.with(&[(l.clone(), Ty::Unit)].into()) != p.1));
        if let Some(l) = ls.iter().find(|l| !m.contains_key(*l)) {
            // Inside of a function for any type, before it is called.
            if self.env.letters.borrow().values().any(|t| *t == Ty::Bad) || args.len() != sig.params.len() {
                m.insert(l.clone(), Ty::Bad);
                let sig = Sig { params: sig.params.iter().map(|p| (p.0.clone(), if p.1.has_any() { Ty::Bad } else { p.1.clone() }, p.2)).collect(), ret: Ty::Bad };
                return self.call_fn(n, n, Some(sig), args, e, ready);
            }
            self.err(Diag::new("E235", pos, format!("it is not clear what {l} is in `{n}`")).hint("an empty list or `none` needs a type: `xs: [int] = []`"));
            return bad(pos);
        }
        let types: Vec<(String, Ty)> = ls.into_iter().map(|l| (l.clone(), m[&l].clone())).collect();
        let name = format!("{n}<{}>", types.iter().map(|t| t.1.to_string()).collect::<Vec<_>>().join(", "));
        fn key(any: &Ty) -> Option<&Ty> {
            match any {
                Ty::Map(k, v) => Some(&**k).filter(|k| matches!(k, Ty::Any(_))).or_else(|| key(v)),
                Ty::List(t) | Ty::Opt(t) => key(t),
                _ => None,
            }
        }
        if let Some(t) = sig.params.iter().find_map(|p| key(&p.1)).map(|k| k.with(&m)).filter(|t| !key_ok(t)) {
            self.err(Diag::new("E225", pos, format!("{t} cannot be a map key")).hint("keys are text, int, uint or flag"));
            return bad(pos);
        }
        let sig = Sig { params: sig.params.iter().map(|p| (p.0.clone(), p.1.with(&m), p.2)).collect(), ret: sig.ret.with(&m) };
        if !self.needs.iter().any(|x| x.name == name) {
            self.needs.push(Need { name: name.clone(), of: n.into(), types, pos });
        }
        self.call_fn(n, &name, Some(sig), args, e, ready)
    }

    /// `n` is the name in the program, `real` the name of the function that is called.
    fn call_fn(&mut self, n: &str, real: &str, sig: Option<Sig>, args: &[Arg], e: &Expr, mut ready: Option<TE>) -> TE {
        let pos = e.pos;
        let te = |k, ty| TE { k, ty, pos };
        if let Some(sig) = sig {
            // Names may change the order, defaults fill the gaps.
            let first = ready.is_some() as usize;
            let mut full: Vec<Arg> = vec![];
            let defaults = self.env.defaults.get(n);
            if args.iter().any(|a| a.name.is_some()) || args.len() < sig.params.len() && defaults.is_some() {
                let mut slots: Vec<Option<Arg>> = sig.params.iter().map(|_| None).collect();
                let mut more = vec![];
                for (i, a) in args.iter().enumerate() {
                    let plain = Arg { name: None, ..a.clone() };
                    let at = match &a.name {
                        None => i,
                        Some((name, np)) => match sig.params.iter().position(|p| p.0 == *name) {
                            Some(at) if slots[at].is_some() => {
                                self.err(Diag::new("E220", *np, format!("`{name}` is given twice")));
                                return bad(pos);
                            }
                            Some(at) => at,
                            None => return self.unknown("E218", "parameter", name, *np, sig.params.iter().map(|p| p.0.clone()).collect()),
                        },
                    };
                    match slots.get_mut(at) {
                        Some(s @ None) => *s = Some(plain),
                        Some(_) => {
                            self.err(Diag::new("E220", a.e.pos, "values without a name come first"));
                            return bad(pos);
                        }
                        None => more.push(plain),
                    }
                }
                for (i, s) in slots.into_iter().enumerate() {
                    match s.or_else(|| defaults?.get(i)?.clone().map(|e| Arg { name: None, is_mut: false, e })) {
                        Some(a) => full.push(a),
                        None => {
                            let need: Vec<&str> = sig.params[i..].iter().map(|p| p.0.as_str()).take(1).collect();
                            self.err(Diag::new("E212", pos, format!("`{n}` needs `{}`", need[0])));
                            return bad(pos);
                        }
                    }
                }
                full.extend(more);
            }
            let args = if full.is_empty() { args } else { &full[..] };
            if args.len() != sig.params.len() {
                let u = sig.params.iter().skip(first).map(|p| format!("{}{}: {}", if p.2 { "mut " } else { "" }, p.0, p.1)).collect::<Vec<_>>();
                self.err(Diag::new("E212", pos, format!("`{n}` takes {} arguments, got {}", sig.params.len() - first, args.len() - first)).hint(format!("{n}({})", u.join(", "))));
            }
            let mut v = vec![];
            let mut roots: Vec<String> = vec![];
            for (i, a) in args.iter().enumerate() {
                let Some((pname, ty, is_mut)) = sig.params.get(i) else {
                    self.expr(&a.e, None);
                    continue;
                };
                if *is_mut {
                    if !a.is_mut {
                        self.err(Diag::new("E303", a.e.pos, format!("`{n}` changes `{pname}`")).replace(a.e.pos, a.e.pos, "mut "));
                    }
                    let t = ready.take().unwrap_or_else(|| self.expr(&a.e, None));
                    if t.ty == Ty::Bad || !self.changeable(&t, &a.e) {
                        continue;
                    }
                    let r = format!("{:?}", root(&t).unwrap());
                    if roots.contains(&r) {
                        self.err(Diag::new("E304", a.e.pos, "the same variable is changed twice in one call"));
                    }
                    roots.push(r);
                    if t.ty != *ty && !t.ty.has_bad() && !ty.has_bad() {
                        let d = Diag::new("E204", a.e.pos, format!("expected {ty}, got {}", t.ty));
                        self.err(d);
                    }
                    let (ty, pos) = (t.ty.clone(), t.pos);
                    v.push(TE { k: TK::MutArg(Box::new(t)), ty, pos });
                } else {
                    if a.is_mut {
                        self.err(Diag::new("E213", a.e.pos, format!("`{n}` does not change `{pname}`")).hint("remove `mut`"));
                    }
                    let t = match ready.take() {
                        Some(t) => self.fit(t, ty, &a.e),
                        None => self.want(&a.e, ty, "argument"),
                    };
                    v.push(t);
                }
            }
            return te(TK::Call(real.into(), v), sig.ret);
        }
        let expect = self.expect.take();
        let expect = expect.as_ref();
        if let Some(b) = BUILTINS.iter().find(|b| b.0 == n) {
            // `input()` without a prompt.
            if n == "ask" && args.is_empty() {
                let empty = te(TK::Str(String::new()), Ty::Str);
                return self.rt(b.3, vec![empty], Ty::Str, pos);
            }
            // The size of an icon may be left out, and may have its name.
            let mut args = args.to_vec();
            if n == "icon" {
                args.iter_mut().skip(2).filter(|a| a.name.as_ref().is_some_and(|n| n.0 == "size")).for_each(|a| a.name = None);
                if args.len() == 2 {
                    args.push(Arg { name: None, is_mut: false, e: Expr { k: EK::Int(1), pos, end: e.end } });
                }
            }
            let a = self.call_args(n, &sig_tys(b.1), &args, pos);
            return self.rt(b.3, a, sig_ty(b.2), pos);
        }
        let count = |c: &mut Self, k: usize| {
            if args.len() != k {
                c.err(Diag::new("E212", pos, format!("`{n}` takes {k} arguments, got {}", args.len())));
            }
            args.len() == k
        };
        match n {
            "parallel" => self.parallel(args, e),
            "say" => {
                let mut parts = vec![];
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        parts.push(te(TK::Str(" ".into()), Ty::Str));
                    }
                    let t = self.expr(&a.e, None);
                    if t.ty == Ty::Unit {
                        self.err(Diag::new("E204", a.e.pos, "this call returns nothing, so it cannot be printed"));
                    }
                    parts.push(self.to_str(t, None));
                }
                let s = match parts.len() {
                    0 => te(TK::Str(String::new()), Ty::Str),
                    1 => parts.pop().unwrap(),
                    _ => te(TK::Concat(parts), Ty::Str),
                };
                te(TK::Rt("print", vec![s]), Ty::Unit)
            }
            "text" => {
                if !count(self, 1) {
                    return bad(pos);
                }
                let t = self.expr(&args[0].e, None);
                self.to_str(t, None)
            }
            "int" | "uint" | "num" => {
                if !count(self, 1) {
                    return bad(pos);
                }
                let to = prim(n).unwrap();
                let t = self.expr(&args[0].e, None);
                match &t.ty {
                    Ty::Bad => te(TK::Int(0), to),
                    f if *f == to => t,
                    Ty::I64 | Ty::U64 | Ty::F64 => {
                        let p = te(TK::Int(pack(pos)), Ty::I64);
                        let name = match (&t.ty, &to) {
                            (Ty::I64, Ty::F64) => "i2f",
                            (Ty::U64, Ty::F64) => "u2f",
                            (Ty::F64, Ty::I64) => "f2i",
                            (Ty::F64, _) => "f2u",
                            _ => "sign",
                        };
                        te(TK::Inline(name, vec![t, p]), to)
                    }
                    Ty::Bool if to == Ty::I64 => te(TK::Inline("b2i", vec![t]), to),
                    Ty::Str => {
                        let d = Diag::new("E211", pos, format!("`{n}` does not read text"));
                        let end = Pos { col: pos.col + 3, ..pos };
                        let f = if to == Ty::F64 { "parse_num" } else { "parse_int" };
                        self.err(d.cause("text may not be a number, so the result is optional").replace(pos, end, f));
                        bad(pos)
                    }
                    f => {
                        let d = Diag::new("E211", pos, format!("cannot convert {f} to {n}"));
                        self.err(d);
                        bad(pos)
                    }
                }
            }
            "len" => {
                let Some(a) = args.first() else { return self.unknown("E219", "function", n, pos, vec![]) };
                let d = Diag::new("E221", pos, "length is a method").fix(
                    "x.len()",
                    vec![
                        Edit { start: pos, end: a.e.pos, text: String::new() },
                        Edit { start: a.e.end, end: e.end, text: ".len()".into() },
                    ],
                );
                self.err(d);
                bad(pos)
            }
            "sqrt" | "floor" => {
                if !count(self, 1) {
                    return bad(pos);
                }
                let t = self.want(&args[0].e, &Ty::F64, "argument");
                te(TK::Inline(if n == "sqrt" { "sqrt" } else { "floor" }, vec![t]), Ty::F64)
            }
            "pow" => {
                let a = self.call_args(n, &[Ty::F64, Ty::F64], args, pos);
                te(TK::Rt("pow", a), Ty::F64)
            }
            "abs" => {
                if !count(self, 1) {
                    return bad(pos);
                }
                let t = self.expr(&args[0].e, expect);
                if !matches!(t.ty, Ty::I64 | Ty::F64 | Ty::Bad) {
                    self.err(Diag::new("E211", pos, format!("`abs` does not work on {}", t.ty)));
                    return bad(pos);
                }
                let (ty, p) = (t.ty.clone(), te(TK::Int(pack(pos)), Ty::I64));
                te(TK::Inline("abs", vec![t, p]), ty)
            }
            "min" | "max" => {
                if !count(self, 2) {
                    return bad(pos);
                }
                let (a, b) = self.pair(&args[0].e, &args[1].e, expect);
                let ty = self.arith(Op::Sub, &a, &b, &args[0].e, &args[1].e);
                te(TK::Inline(if n == "min" { "min" } else { "max" }, vec![a, b]), ty)
            }
            _ => {
                for a in args {
                    self.expr(&a.e, None);
                }
                let mut all: Vec<String> = self.env.fns.keys().cloned().collect();
                all.extend(self.env.structs.keys().cloned());
                all.extend(BUILTINS.iter().map(|b| b.0.to_string()).filter(|b| !b.contains('.')));
                all.extend(SPECIAL.iter().filter(|s| **s != "len").map(|s| s.to_string()));
                let alias = [("println", "say"), ("printf", "say"), ("echo", "say"), ("range", ""), ("int", "parse_int"), ("float", "parse_num"), ("open", "read_file"), ("listdir", "list_dir")];
                if let Some((_, to)) = alias.iter().find(|a| a.0 == n) {
                    let d = Diag::new("E219", pos, format!("unknown function `{n}`"));
                    let end = Pos { col: pos.col + n.len() as u32, ..pos };
                    self.err(if to.is_empty() { d.hint("write `each i in 0..n`") } else { d.replace(pos, end, *to) });
                    return bad(pos);
                }
                self.unknown("E219", "function", n, pos, all)
            }
        }
    }

    /// `json.write(x)` for any value, and `x: T? = json.read(text)`.
    fn json(&mut self, n: &str, args: &[Arg], pos: Pos, expect: Option<&Ty>) -> TE {
        let te = |k, ty| TE { k, ty, pos };
        if args.len() != 1 {
            self.err(Diag::new("E212", pos, format!("`json.{n}` takes 1 arguments, got {}", args.len())));
            return bad(pos);
        }
        if n == "write" {
            let t = self.expr(&args[0].e, None);
            if t.ty == Ty::Unit {
                self.err(Diag::new("E204", args[0].e.pos, "this call returns nothing"));
                return bad(pos);
            }
            return te(TK::Inline("json_write", vec![t]), Ty::Str);
        }
        let a = self.want(&args[0].e, &Ty::Str, "argument");
        let ty = match expect {
            Some(Ty::Opt(t)) if !t.has_bad() => Ty::Opt(t.clone()),
            Some(t) if !t.has_bad() && *t != Ty::Unit => Ty::Opt(Box::new(t.clone())),
            _ => {
                self.err(Diag::new("E209", pos, "into what is this read?").hint("say the type: `x: Config? = json.read(text)`; for one value: `json.get(text, \"user.name\")`"));
                return bad(pos);
            }
        };
        te(TK::Inline("json_read", vec![a]), ty)
    }

    /// `parallel(f, xs, more...)`: `f(x, more...)` for every element, on all cores.
    fn parallel(&mut self, args: &[Arg], e: &Expr) -> TE {
        let pos = e.pos;
        let te = |k, ty| TE { k, ty, pos };
        const USE: &str = "results = parallel(work, xs)  calls work(x) for every x";
        let f = match args.first().map(|a| &a.e.k) {
            // Any other value that is a function.
            Some(k) if args.len() == 2 && (matches!(k, EK::Var(f) if self.find(f).is_some()) || matches!(k, EK::Lambda(..) | EK::Apply(..) | EK::Call(..) | EK::Index(..) | EK::Method(..))) => {
                let xs = self.expr(&args[1].e, None);
                let Ty::List(t) = xs.ty.clone() else {
                    if xs.ty != Ty::Bad {
                        self.err(Diag::new("E227", args[1].e.pos, format!("`parallel` needs a list, got {}", xs.ty)).hint(USE));
                    }
                    return bad(pos);
                };
                // What it gives is not known yet.
                let f = self.expr(&args[0].e, Some(&Ty::Fn(vec![(*t).clone()], Box::new(Ty::Any("?".into())))));
                return match f.ty.clone() {
                    Ty::Fn(p, r) if p == [(*t).clone()] => {
                        let ty = if *r == Ty::Unit { Ty::Unit } else { Ty::List(r) };
                        te(TK::Parallel(String::new(), vec![xs, f]), ty)
                    }
                    Ty::Bad => bad(pos),
                    o => {
                        self.err(Diag::new("E227", args[0].e.pos, format!("`parallel` needs a function that takes {t}, got {o}")).hint(USE));
                        bad(pos)
                    }
                };
            }
            Some(EK::Var(f)) if args.len() > 1 => f.clone(),
            Some(EK::Field(b, f, _)) if args.len() > 1 && matches!(&b.k, EK::Var(m) if self.env.modules.contains(m)) => f.clone(),
            _ => {
                self.err(Diag::new("E227", pos, "`parallel` needs a function name and a list").hint(USE));
                return bad(pos);
            }
        };
        let Some(sig) = self.env.fns.get(&f).cloned() else {
            let all = self.env.fns.keys().cloned().collect();
            return self.unknown("E219", "function", &f, args[0].e.pos, all);
        };
        if self.env.any.contains_key(&f) {
            self.err(Diag::new("E235", args[0].e.pos, format!("`{f}` is for any type; `parallel` needs a function with exact types")));
            return bad(pos);
        }
        if let Some(p) = sig.params.iter().find(|p| p.2) {
            let d = Diag::new("E227", args[0].e.pos, format!("`{f}` changes `{}`, so it cannot run in parallel", p.0));
            self.err(d.hint("return the new value instead"));
            return bad(pos);
        }
        if sig.params.len() != args.len() - 1 {
            let d = Diag::new("E212", pos, format!("`{f}` takes {} arguments, got {}", sig.params.len(), args.len() - 1));
            self.err(d.hint(USE));
            return bad(pos);
        }
        let mut v = vec![];
        for (i, a) in args[1..].iter().enumerate() {
            let t = &sig.params[i].1;
            v.push(if i == 0 { self.want(&a.e, &Ty::List(Box::new(t.clone())), "list") } else { self.want(&a.e, t, "argument") });
        }
        let ty = if sig.ret == Ty::Unit { Ty::Unit } else { Ty::List(Box::new(sig.ret)) };
        TE { k: TK::Parallel(f, v), ty, pos }
    }

    /// `it > 2`, written where a function is needed, is `to(it) it > 2`.
    fn with_it(&self, e: &Expr) -> Option<Expr> {
        // A variable of the program keeps its name; the `it` of an outer function gives way.
        let taken = match self.find("it") {
            Some((TK::Local(i), _)) => !self.fixed.contains_key(&i),
            o => o.is_some(),
        };
        if matches!(e.k, EK::Lambda(..)) || taken || self.env.fns.contains_key("it") || !self.has_it(e) {
            return None;
        }
        Some(Expr { k: EK::Lambda(vec![("it".into(), e.pos, None)], Box::new(e.clone())), pos: e.pos, end: e.end })
    }
    /// Whether `it` is meant for this function, and not for one deeper in it.
    fn has_it(&self, e: &Expr) -> bool {
        let of_inner = |n: &str, i: usize| self.env.fns.get(n).and_then(|s| s.params.get(i)).is_some_and(|p| matches!(p.1, Ty::Fn(..)));
        match &e.k {
            EK::Var(n) => n == "it",
            EK::List(v) | EK::Tuple(v) => v.iter().any(|x| self.has_it(x)),
            EK::Map(v) => v.iter().any(|x| self.has_it(&x.0) || self.has_it(&x.1)),
            EK::Fill(a, b) | EK::Bin(_, a, b) | EK::Index(a, b) => self.has_it(a) || self.has_it(b),
            EK::Pick(a, b, c) => self.has_it(a) || self.has_it(b) || self.has_it(c),
            EK::Neg(a) | EK::Not(a) | EK::Field(a, ..) | EK::Try(a) => self.has_it(a),
            EK::Apply(f, a) => self.has_it(f) || a.iter().any(|a| self.has_it(&a.e)),
            EK::Lambda(v, b) => v.is_empty() && self.has_it(b),
            EK::Str(v) => v.iter().any(|p| matches!(p, SPart::Expr(x, _) if self.has_it(x))),
            EK::Call(n, a) => a.iter().enumerate().any(|(i, a)| !of_inner(n, i) && self.has_it(&a.e)),
            EK::Method(b, n, _, a) => self.has_it(b) || !EACH.contains(&n.as_str()) && a.iter().enumerate().any(|(i, a)| !of_inner(n, i + 1) && self.has_it(&a.e)),
            EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::None => false,
        }
    }

    fn method(&mut self, b: &Expr, n: &str, np: Pos, args: &[Arg], e: &Expr) -> TE {
        let pos = e.pos;
        let te = |k, ty| TE { k, ty, pos };
        let recv = self.expr(b, None);
        if n == "~" {
            if !recv.ty.is_int() && recv.ty != Ty::Bad {
                self.err(Diag::new("E211", pos, format!("`~` works on the bits of int and uint, not {}", recv.ty)));
                return bad(pos);
            }
            let ty = recv.ty.clone();
            let all = te(TK::Int(-1), ty.clone());
            return te(TK::Bin(Op::BitXor, Box::new(recv), Box::new(all)), ty);
        }
        // `task.finish()` is `finish(mut task)`, for every function whose first parameter fits.
        let own = match &recv.ty {
            Ty::Str => STR_METHODS.iter().any(|m| m.0 == n),
            Ty::List(_) => LIST_METHODS.contains(&n),
            Ty::Map(..) => MAP_METHODS.contains(&n),
            Ty::Task(_) => TASK_METHODS.contains(&n),
            Ty::Struct(s) => self.env.structs[s].iter().any(|f| f.0 == n && matches!(f.1, Ty::Fn(..))),
            _ => false,
        };
        if !own
            && recv.ty != Ty::Bad
            && let Some(p) = self.env.fns.get(n).and_then(|s| s.params.first())
            && (p.1 == recv.ty || matches!(&p.1, Ty::Opt(t) if **t == recv.ty) || p.1.has_any() && self.real(&p.1, &recv.ty))
        {
            let mut all = vec![Arg { name: None, is_mut: p.2, e: b.clone() }];
            all.extend(args.iter().cloned());
            self.ready = Some(recv);
            return self.call(n, &all, &Expr { k: EK::None, pos: np, end: e.end }, None);
        }
        if n == "empty" && args.is_empty() && matches!(recv.ty, Ty::Str | Ty::List(_) | Ty::Map(..)) {
            let len = self.method(b, "len", np, args, e);
            return te(TK::Bin(Op::Eq, Box::new(len), Box::new(te(TK::Int(0), Ty::I64))), Ty::Bool);
        }
        // `ball.jump(2, 900)`: what the language itself can do with a built-in thing.
        if let Ty::Struct(s) = &recv.ty
            && let Some(b) = BUILTINS.iter().find(|b| b.0.strip_prefix(s.as_str()).and_then(|r| r.strip_prefix('.')) == Some(n))
        {
            self.loose = true;
            let mut a = self.call_args(n, &sig_tys(b.1), args, np);
            a.insert(0, recv);
            return self.rt(b.3, a, sig_ty(b.2), pos);
        }
        match recv.ty.clone() {
            Ty::Bad => {
                for a in args {
                    self.expr(&a.e, None);
                }
                bad(pos)
            }
            Ty::Str => {
                let Some(m) = STR_METHODS.iter().find(|m| m.0 == n) else {
                    let all: Vec<String> = STR_METHODS.iter().map(|m| m.0.to_string()).collect();
                    let list = all.join(" ");
                    let t = self.unknown("E222", "text method", n, np, all);
                    let d = self.out.last_mut().unwrap();
                    if d.fix.is_none() {
                        d.hint = Some(list);
                    }
                    return t;
                };
                let mut a = self.call_args(n, &sig_tys(m.1), args, np);
                if m.3.ends_with('!')
                    && let Some(TE { k: TK::Str(p), pos: at, .. }) = a.first()
                    && ["fits", "groups", "find_all", "replace_all"].contains(&n)
                    && let Err((i, why)) = kinrt::pattern::Pattern::new(p)
                {
                    let raw = args[0].e.end.col as usize >= at.col as usize + p.chars().count() + 3;
                    let at = Pos { col: at.col + i as u32 + 1 + raw as u32, ..*at };
                    self.err(Diag::new("E232", at, why).hint(r#"write patterns as r"\d+", without `\\` and `{{`"#));
                }
                a.insert(0, recv);
                self.rt(m.3, a, sig_ty(m.2), pos)
            }
            Ty::List(t) => {
                let t = *t;
                let lt = Ty::List(Box::new(t.clone()));
                let p = te(TK::Int(pack(pos)), Ty::I64);
                if EACH.contains(&n) && (n != "sort" || !args.is_empty()) {
                    let what = EACH.iter().find(|w| **w == n).unwrap();
                    return self.each(what, recv, b, t, args, pos);
                }
                if n == "first" || n == "last" {
                    self.call_args(n, &[], args, np);
                    return te(TK::Inline(if n == "first" { "list_first" } else { "list_last" }, vec![recv]), Ty::Opt(Box::new(t)));
                }
                if n == "unique" {
                    self.call_args(n, &[], args, np);
                    return te(TK::Inline("list_unique", vec![recv]), lt);
                }
                if n == "index" {
                    let mut a = self.call_args(n, &[t], args, np);
                    a.insert(0, recv);
                    return te(TK::Inline("list_index", a), Ty::Opt(Box::new(Ty::I64)));
                }
                if n == "sum" || n == "min" || n == "max" {
                    self.call_args(n, &[], args, np);
                    if !(t.is_num() || t == Ty::Bad || t == Ty::Str && n != "sum") {
                        self.err(Diag::new("E211", np, format!("`{n}` does not work on a list of {t}")).hint(format!("xs.map(to(x) x.price).{n}()")));
                        return bad(pos);
                    }
                    let (sym, ty) = match n {
                        "sum" => ("list_sum", t),
                        "min" => ("list_min", Ty::Opt(Box::new(t))),
                        _ => ("list_max", Ty::Opt(Box::new(t))),
                    };
                    return te(TK::Inline(sym, vec![recv]), ty);
                }
                // (name, parameters, result); the first group changes the list.
                let change: Option<(&'static str, Vec<Ty>, Ty)> = match n {
                    "push" => Some(("push", vec![t.clone()], Ty::Unit)),
                    "pop" => Some(("pop", vec![], Ty::Opt(Box::new(t.clone())))),
                    "insert" => Some(("insert", vec![Ty::I64, t.clone()], Ty::Unit)),
                    "remove" => Some(("remove", vec![Ty::I64], t.clone())),
                    "clear" => Some(("clear", vec![], Ty::Unit)),
                    "sort" => Some(("sort", vec![], Ty::Unit)),
                    "reverse" => Some(("reverse", vec![], Ty::Unit)),
                    _ => None,
                };
                if let Some((op, ps, ret)) = change {
                    if op == "sort" && !(t.is_num() || t == Ty::Str || t == Ty::Bad) {
                        self.err(Diag::new("E211", np, format!("cannot sort a list of {t}")).hint("say by what: `xs.sort(to(x) x.price)`"));
                    }
                    let mut a = self.call_args(n, &ps, args, np);
                    if !self.changeable(&recv, b) {
                        return te(TK::Int(0), Ty::Bad);
                    }
                    a.insert(0, recv);
                    a.push(p);
                    return te(TK::ListOp(op, a), ret);
                }
                match n {
                    "len" => {
                        self.call_args(n, &[], args, np);
                        te(TK::Inline("list_len", vec![recv]), Ty::I64)
                    }
                    "contains" => {
                        let mut a = self.call_args(n, &[t], args, np);
                        a.insert(0, recv);
                        te(TK::Inline("list_contains", a), Ty::Bool)
                    }
                    "slice" => {
                        let mut a = self.call_args(n, &[Ty::I64, Ty::I64], args, np);
                        a.insert(0, recv);
                        te(TK::Inline("list_slice", a), lt)
                    }
                    "join" => {
                        if t != Ty::Str && t != Ty::Bad {
                            self.err(Diag::new("E211", np, format!("`join` needs [text], got {lt}")));
                        }
                        let mut a = self.call_args(n, &[Ty::Str], args, np);
                        a.insert(0, recv);
                        te(TK::Rt("list_join", a), Ty::Str)
                    }
                    _ => {
                        for a in args {
                            self.expr(&a.e, None);
                        }
                        if n == "append" || n == "add" {
                            let end = Pos { col: np.col + n.len() as u32, ..np };
                            self.err(Diag::new("E222", np, format!("unknown list method `{n}`")).replace(np, end, "push"));
                            return bad(pos);
                        }
                        let t = self.unknown("E222", "list method", n, np, LIST_METHODS.iter().map(|s| s.to_string()).collect());
                        let d = self.out.last_mut().unwrap();
                        if d.fix.is_none() {
                            d.hint = Some(match crate::packages::has(n) {
                                Some(m) => format!("the library has it: write `use {m}` at the top"),
                                None => LIST_METHODS.join(" "),
                            });
                        }
                        t
                    }
                }
            }
            Ty::Map(k, v) => {
                let (k, v) = (*k, *v);
                let mut a = match n {
                    "get" | "contains" | "remove" => self.call_args(n, &[k.clone()], args, np),
                    "len" | "keys" | "values" | "clear" => self.call_args(n, &[], args, np),
                    _ => {
                        for a in args {
                            self.expr(&a.e, None);
                        }
                        let end = Pos { col: np.col + n.chars().count() as u32, ..np };
                        if n == "has" || n == "contains_key" || n == "pop" {
                            let d = Diag::new("E222", np, format!("unknown map method `{n}`"));
                            self.err(d.replace(np, end, if n == "pop" { "remove" } else { "contains" }));
                            return bad(pos);
                        }
                        let t = self.unknown("E222", "map method", n, np, MAP_METHODS.iter().map(|s| s.to_string()).collect());
                        let d = self.out.last_mut().unwrap();
                        if d.fix.is_none() {
                            let set = n == "insert" || n == "set" || n == "push";
                            d.hint = Some(if set { "m[key] = value".into() } else { MAP_METHODS.join(" ") });
                        }
                        return t;
                    }
                };
                if (n == "remove" || n == "clear") && !self.changeable(&recv, b) {
                    return te(TK::Int(0), Ty::Bad);
                }
                a.insert(0, recv);
                let opt = Ty::Opt(Box::new(v.clone()));
                match n {
                    "len" => te(TK::Inline("list_len", a), Ty::I64),
                    "get" => te(TK::Inline("map_get", a), opt),
                    "contains" => te(TK::Inline("map_has", a), Ty::Bool),
                    "keys" => te(TK::Inline("map_keys", a), Ty::List(Box::new(k))),
                    "values" => te(TK::Inline("map_values", a), Ty::List(Box::new(v))),
                    "remove" => te(TK::ListOp("map_remove", a), opt),
                    _ => te(TK::ListOp("map_clear", a), Ty::Unit),
                }
            }
            Ty::Task(r) if TASK_METHODS.contains(&n) => {
                self.call_args(n, &[], args, np);
                match (n, *r) {
                    ("done", _) => te(TK::Rt("task_done", vec![recv]), Ty::Bool),
                    (_, Ty::Unit) => te(TK::Rt("task_join", vec![recv]), Ty::Unit),
                    (_, r) => te(TK::Inline("task_wait", vec![recv]), r),
                }
            }
            // A function kept in a field: `item.action(3)`.
            Ty::Struct(s) if self.env.structs[&s].iter().any(|f| f.0 == n && matches!(f.1, Ty::Fn(..))) => {
                let i = self.env.structs[&s].iter().position(|f| f.0 == n).unwrap();
                let ft = self.env.structs[&s][i].1.clone();
                let Ty::Fn(ps, ret) = ft.clone() else { unreachable!() };
                let a = self.call_args(n, &ps, args, np);
                te(TK::CallPtr(Box::new(te(TK::Field(Box::new(recv), i), ft)), a), *ret)
            }
            t => {
                let d = Diag::new("E222", np, format!("{t} has no method `{n}`"));
                let d = match crate::packages::has(n) {
                    Some(m) => {
                        self.err(d.hint(format!("the library has it: write `use {m}` at the top")));
                        return bad(pos);
                    }
                    None => d,
                };
                let d = match &t {
                    Ty::Opt(_) => d.hint("unwrap it: `if let x = ...` or `?? default`"),
                    Ty::Struct(_) => d.hint(format!("a method is a function: `to {n}(x: {t})`")),
                    _ => d,
                };
                self.err(d);
                bad(pos)
            }
        }
    }
}

pub fn pack(p: Pos) -> i64 {
    ((p.line as i64) << 32) | p.col as i64
}
