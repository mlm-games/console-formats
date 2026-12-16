use glam::Vec3;

const CHUNK_LEN: usize = 12;
const MULT_LEN: usize = 0x0C;
const ROOM_GROUP_LEN: usize = 0x08;
const ROOM_INDEX_MASK: u8 = 0x3F;
const SEA_HALF_SPAN: f32 = 450_000.0;
const SEA_CELL_SIZE: f32 = 100_000.0;
const SEA_CHART_MIN: i32 = 1;
const SEA_CHART_MAX: i32 = 7;
const SEA_CHART_SIDE: i32 = 7;
const STAG_LEN: usize = 0x20;
const EXIT_LEN: usize = 0x0C;
const ENVR_LEN: usize = 0x08;
const COLO_LEN: usize = 0x0C;
const PALE_LEN: usize = 0x2C;
const VIRT_LEN: usize = 0x24;
const ACTOR_LEN: usize = 0x20;
const SCALED_ACTOR_LEN: usize = 0x24;
const CAMERA_LEN: usize = 0x14;
const ARROW_LEN: usize = 0x14;
const CAM_TYPE_LEN: usize = 16;
const EVENT_LEN: usize = 0x18;
const FILI_LEN: usize = 0x08;
const EVENT_NAME_LEN: usize = 15;
const ACTOR_NAME_LEN: usize = 8;
const SEA_ACTOR: &str = "sea";
pub const DEFAULT_WAVE_MAX: u8 = 10;
pub const NO_ROOM: i8 = -1;
const BOOT_TIME: f32 = 165.0;
const TIME_H_SCALE: f32 = 15.0;
/// `l_time_attribute` (`tww/src/d/d_kankyo_data.cpp:12-15`): the time range,
/// then the two palette indices blended across it.
const SCHEDULE: [(f32, f32, u8, u8); 11] = [
    (0.0, 90.0, 5, 5),
    (90.0, 105.0, 5, 0),
    (105.0, 120.0, 0, 1),
    (120.0, 150.0, 1, 2),
    (150.0, 270.0, 2, 2),
    (270.0, 285.0, 2, 3),
    (285.0, 300.0, 3, 4),
    (300.0, 315.0, 4, 5),
    (315.0, 360.0, 5, 5),
    (360.0, 360.0, 5, 5),
    (360.0, 360.0, 5, 5),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DzsError {
    Truncated,
    BadTable,
    BadRecord,
}

impl DzsError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Truncated => "dzs truncated",
            Self::BadTable => "dzs table out of range",
            Self::BadRecord => "dzs record out of range",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub trans: [f32; 2],
    pub angle: i16,
    pub room: u8,
    pub wave_max: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaletteEntry {
    pub actor_c0: [u8; 3],
    pub actor_k0: [u8; 3],
    pub bg0_c0: [u8; 3],
    pub bg0_k0: [u8; 3],
    pub bg1_c0: [u8; 3],
    pub bg1_k0: [u8; 3],
    pub bg2_c0: [u8; 3],
    pub bg2_k0: [u8; 3],
    pub bg3_c0: [u8; 3],
    pub bg3_k0: [u8; 3],
    pub fog: [u8; 3],
    pub virt_idx: u8,
    pub fog_start: f32,
    pub fog_end: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StageActor {
    pub name: String,
    pub parameters: u32,
    pub pos: [f32; 3],
    pub angle: [i16; 3],
    pub set_id: u16,
    pub room: i8,
    pub scale: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageExit {
    pub stage: String,
    pub start: u8,
    pub room: u8,
    pub wipe: u8,
}

/// `stage_camera2_data_class`, `d_stage.h:166-172`: one row of `CAMR` or `RCAM`. `cam_type` is the
/// sixteen raw bytes of `m_cam_type`, NUL-terminated on entry rather than space-padded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageCameraEntry {
    pub cam_type: String,
    pub arrow_idx: u8,
    pub field_0x11: u8,
    pub field_0x12: u8,
    pub field_0x13: u8,
}

/// `stage_arrow_data_class`, `d_stage.h:181-186`: one row of `AROB` or `RARO`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageArrowEntry {
    pub position: Vec3,
    pub angle: [i16; 3],
    pub field_0x12: i16,
}

/// `stage_camera_class` with `stage_arrow_class`: the pair a stage or room file carries and the
/// pair `dStage_dt_c::getCamera` and `getArrow` answer with, `d_stage.h:360-372`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageCameras {
    pub cameras: Vec<StageCameraEntry>,
    pub arrows: Vec<StageArrowEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageHeader {
    pub save_table: u8,
    pub time_h: i8,
    pub stage_type: u32,
    pub schbit_sec: u8,
    pub schbit_enable: u8,
    pub near_plane: f32,
    pub far_plane: f32,
    /// `stage_stag_info_class::mCameraMapToolID`, `d_stage.h:69`, the `CAMR` row the camera
    /// starts on, `d_camera.cpp:203-213`.
    pub camera_map_tool_id: u8,
    /// `stage_stag_info_class::mParticleSceneNo`, `d_stage.h:76`: the packed particle token whose
    /// low three bits are `dStage_stagInfo_GetUpButton` and whose next eight are
    /// [`StageHeader::particle_no`].
    pub particle_scene_no: u16,
}

impl StageHeader {
    /// `dStage_stagInfo_GetParticleNo` - `d_stage.h:1047-1049`: `(mParticleSceneNo >> 3) & 0xFF`,
    /// the number `d_s_play.cpp:1378-1379` hands `dPa_control_c::readScene`
    /// (`d_particle.cpp:757-770`), which reads `/res/Particle/Pscene%03d.jpc`. `0xFF` is that
    /// reader's own "no archive" (`:758-760`).
    pub fn particle_no(&self) -> u8 {
        ((self.particle_scene_no >> 3) & 0xFF) as u8
    }
}

#[derive(Debug)]
pub struct StageTables {
    placements: Vec<Placement>,
    room_groups: Vec<Vec<u8>>,
    stag: Option<StageHeader>,
    envr: Vec<[u8; 8]>,
    colo: Vec<[u8; 8]>,
    palettes: Vec<PaletteEntry>,
    skies: Vec<VrboxEntry>,
    actors: Vec<StageActor>,
    exits: Vec<StageExit>,
    events: Vec<String>,
    event_switches: Vec<u8>,
    cameras: StageCameras,
    name: String,
    has_sea: bool,
}

/// The blended `Virt` colours at one clock time, sRGB bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VrboxColors {
    pub sky: [u8; 3],
    pub kasumi: [u8; 3],
    pub kumo: [u8; 3],
    pub kumo_alpha: u8,
    pub uso_umi: [u8; 3],
}

/// One `Virt` record (`stage_vrbox_info_class`, `tww/include/d/d_stage.h:41-55`):
/// the cloud colours the dome pass tints with and the sky colour, all sRGB bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VrboxEntry {
    pub kumo: [u8; 3],
    pub kumo_alpha: u8,
    pub center: [u8; 3],
    pub sky: [u8; 3],
    pub uso_umi: [u8; 3],
    pub kasumi: [u8; 3],
}

type ChunkNode = ([u8; 4], u32, u32);

fn chunk_nodes(data: &[u8]) -> Result<Vec<ChunkNode>, DzsError> {
    let chunk_count = read_u32(data, 0)?;
    let nodes_end = table_end(4, chunk_count as usize, CHUNK_LEN)?;
    if nodes_end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut nodes = Vec::with_capacity(chunk_count as usize);
    for index in 0..chunk_count as usize {
        let at = 4 + index * CHUNK_LEN;
        nodes.push((
            [data[at], data[at + 1], data[at + 2], data[at + 3]],
            read_u32(data, at + 4)?,
            read_u32(data, at + 8)?,
        ));
    }
    Ok(nodes)
}

/// `dStage_dt_c_offsetToPtr` (`d_stage.cpp:2052-2055`) leaves a zero node offset as the null
/// pointer, so a node that carries one addresses no chunk and a later node of the same tag is not
/// consulted - the decoder breaks on the first tag match (`:2035-2039`).
fn chunk_locate(nodes: &[ChunkNode], tag: &[u8; 4]) -> Option<(u32, u32)> {
    nodes
        .iter()
        .find(|(name, ..)| name == tag)
        .and_then(|(_, count, offset)| (*offset != 0).then_some((*count, *offset)))
}

fn layer_chunk(layer: u8) -> Option<[u8; 4]> {
    let digit = match layer {
        0..=9 => b'0' + layer,
        10 => b'a',
        11 => b'b',
        _ => return None,
    };
    Some([b'A', b'C', b'T', digit])
}

fn scene_chunk(layer: u8) -> Option<u8> {
    match layer {
        0..=9 => Some(b'0' + layer),
        10 => Some(b'a'),
        11 => Some(b'b'),
        _ => None,
    }
}

/// `dStage_dt_c_roomLoader`'s `RCAM` and `RARO`, `d_stage.cpp:2182-2183`: the pair one room file
/// installs on its own `dStage_roomDt_c`, which is what `dComIfGp_getRoomCamera` and
/// `dComIfGp_getRoomArrow` return, `d_com_inf_game.cpp:644-666`. A room file without them leaves
/// those pointers null, which the camera reads as no camera at all.
pub fn room_cameras(data: &[u8]) -> Result<StageCameras, DzsError> {
    let nodes = chunk_nodes(data)?;
    parse_camera_tables(
        data,
        |tag: &[u8; 4]| chunk_locate(&nodes, tag),
        b"RCAM",
        b"RARO",
    )
}

/// `dStage_dt_c_roomLoader`'s `SCLS` row, `d_stage.cpp:2166`/`:2189`: the same
/// `stage_scls_info_dummy_class` loader the stage's own `SCLS` goes through
/// (`dStage_sclsInfoInit`, `:1683-1686`), installed on the room's `dStage_roomDt_c`, which is the
/// table `dComIfG_roomControl_getStatusRoomDt(room)->getSclsInfo()` answers (`d_lib.cpp:245-246`).
/// A room file without the chunk answers an empty table, which `dLib_setNextStageBySclsNum` reads
/// as no destination at all (`:248-250`).
pub fn room_exits(data: &[u8]) -> Result<Vec<StageExit>, DzsError> {
    let nodes = chunk_nodes(data)?;
    let Some((count, offset)) = chunk_locate(&nodes, b"SCLS") else {
        return Ok(Vec::new());
    };
    parse_exits(data, count, offset)
}

/// `dStage_Lbnk_c` (`d_stage.h:310-313`): the room file's `LBNK` chunk - one bank number per
/// layer - which `d_s_room.cpp:220-231` reads a room's demo archive name out of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageLbnk {
    entries: Vec<u8>,
}

impl StageLbnk {
    /// `lbnk->m_entries[dComIfG_play_c::getLayerNo(roomNo)]` - `d_s_room.cpp:224-226`. `0xFF` is
    /// the table's own "no bank" and answers `None`, which is the `bank != 0xFF` test the
    /// reference makes (`:226`); a layer the table does not carry is the reference's
    /// out-of-bounds read and answers `None` too.
    pub fn bank(&self, layer: u8) -> Option<u8> {
        match self.entries.get(usize::from(layer)) {
            Some(&0xFF) | None => None,
            Some(&bank) => Some(bank),
        }
    }
}

/// The room file's `LBNK` chunk, which `dStage_dt_c_roomLoader` installs through
/// `dStage_lbnkInfoInit` (`d_stage.cpp:2194`, `:1967-1972`): the node's count bytes at the node's
/// offset. A room file without the chunk answers the empty table, which is what the reference's
/// null `getLbnk()` reads as.
pub fn room_lbnk(data: &[u8]) -> Result<StageLbnk, DzsError> {
    let nodes = chunk_nodes(data)?;
    match chunk_locate(&nodes, b"LBNK") {
        Some((count, offset)) => Ok(StageLbnk {
            entries: parse_records(data, count, offset, 1, read_u8)?,
        }),
        None => Ok(StageLbnk::default()),
    }
}

/// `dStage_FileList_dt_c` (`d_stage.h:291-294`): the one record a room file's `FILI` chunk
/// carries. Every inline `dStage_FileList_dt_*` reads a bitfield of `mParam`; only the particle
/// number is read by the room flow this port follows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StageFileList {
    pub param: u32,
    pub sea_level: f32,
}

impl StageFileList {
    /// `dStage_FileList_dt_GetParticleNo` - `d_stage.h:1118-1120`: `(mParam & 0x1FE00000) >> 21`,
    /// the number `d_s_room.cpp:240` hands `dPa_control_c::readScene` (`d_particle.cpp:757-770`).
    /// `0xFF` is that reader's own "no archive" (`:758-760`).
    pub fn particle_no(&self) -> u8 {
        ((self.param & 0x1FE00000) >> 21) as u8
    }
}

/// The room file's `FILI` chunk, which `dStage_dt_c_roomLoader` installs through
/// `dStage_filiInfoInit` (`d_stage.cpp:2192`, `:1630-1638`): the single record at the node's
/// offset. A room file whose `FILI` node is absent or empty answers `None`, which is the null
/// `setFileListInfo(NULL)` the same function makes when its count is zero (`:1631-1632`).
pub fn room_file_list(data: &[u8]) -> Result<Option<StageFileList>, DzsError> {
    let nodes = chunk_nodes(data)?;
    let Some((count, offset)) = chunk_locate(&nodes, b"FILI") else {
        return Ok(None);
    };
    if count == 0 {
        return Ok(None);
    }
    let at = offset as usize;
    if table_end(at, 1, FILI_LEN)? > data.len() {
        return Err(DzsError::BadTable);
    }
    Ok(Some(StageFileList {
        param: read_u32(data, at)?,
        sea_level: read_f32(data, at + 4)?,
    }))
}

pub fn room_actors(data: &[u8], room: i8, layer: u8) -> Result<Vec<StageActor>, DzsError> {
    let nodes = chunk_nodes(data)?;
    let mut actors = Vec::new();
    for tag in [b"ACTR", b"TGOB"] {
        if let Some((count, offset)) = chunk_locate(&nodes, tag) {
            actors.extend(parse_actors(data, count, offset, room, false)?);
        }
    }
    for tag in [b"TGSC", b"DOOR"] {
        if let Some((count, offset)) = chunk_locate(&nodes, tag) {
            actors.extend(parse_actors(data, count, offset, room, true)?);
        }
    }
    if let Some(tag) = layer_chunk(layer) {
        if let Some((count, offset)) = chunk_locate(&nodes, &tag) {
            actors.extend(parse_actors(data, count, offset, room, false)?);
        }
    }
    for tag in [
        Some([b'S', b'C', b'O', b'B']),
        scene_chunk(layer).map(|digit| [b'S', b'C', b'O', digit]),
    ]
    .into_iter()
    .flatten()
    {
        if let Some((count, offset)) = chunk_locate(&nodes, &tag) {
            actors.extend(parse_actors(data, count, offset, room, true)?);
        }
    }
    if let Some((count, offset)) = chunk_locate(&nodes, b"TGDR") {
        actors.extend(parse_actors(data, count, offset, room, true)?);
    }
    Ok(actors)
}

pub fn parse(data: &[u8]) -> Result<StageTables, DzsError> {
    let nodes = chunk_nodes(data)?;
    let locate = |tag: &[u8; 4]| chunk_locate(&nodes, tag);
    let placements = match locate(b"MULT") {
        Some((count, offset)) => parse_placements(data, count, offset)?,
        None => Vec::new(),
    };
    let room_groups = match locate(b"RTBL") {
        Some((count, offset)) => parse_room_groups(data, count, offset)?,
        None => Vec::new(),
    };
    let stag = match locate(b"STAG") {
        Some((_, offset)) => Some(parse_stag(data, offset)?),
        None => None,
    };
    let envr = match locate(b"EnvR") {
        Some((count, offset)) => {
            parse_records::<[u8; 8]>(data, count, offset, ENVR_LEN, read_array)?
        }
        None => Vec::new(),
    };
    let colo = match locate(b"Colo") {
        Some((count, offset)) => {
            parse_records::<[u8; 8]>(data, count, offset, COLO_LEN, read_array)?
        }
        None => Vec::new(),
    };
    let palettes = match locate(b"Pale") {
        Some((count, offset)) => parse_records(data, count, offset, PALE_LEN, parse_palette)?,
        None => Vec::new(),
    };
    let skies = match locate(b"Virt") {
        Some((count, offset)) => parse_records(data, count, offset, VIRT_LEN, |data, at| {
            Ok(VrboxEntry {
                kumo: read_array(data, at + 0x10)?,
                kumo_alpha: *data.get(at + 0x13).ok_or(DzsError::Truncated)?,
                center: read_array(data, at + 0x14)?,
                sky: read_array(data, at + 0x18)?,
                uso_umi: read_array(data, at + 0x1B)?,
                kasumi: read_array(data, at + 0x1E)?,
            })
        })?,
        None => Vec::new(),
    };
    let mut actors = match locate(b"ACTR") {
        Some((count, offset)) => parse_actors(data, count, offset, NO_ROOM, false)?,
        None => Vec::new(),
    };
    // `dStage_dt_c_stageLoader`'s `TGOB` row, `d_stage.cpp:2161`: the stage file's own actors
    // chunk, read through `dStage_actorInit` like `ACTR`.
    if let Some((count, offset)) = locate(b"TGOB") {
        actors.extend(parse_actors(data, count, offset, NO_ROOM, false)?);
    }
    for tag in [b"TGSC", b"SCOB", b"DOOR", b"TGDR"] {
        if let Some((count, offset)) = locate(tag) {
            actors.extend(parse_actors(data, count, offset, NO_ROOM, true)?);
        }
    }
    let exits = match locate(b"SCLS") {
        Some((count, offset)) => parse_exits(data, count, offset)?,
        None => Vec::new(),
    };
    let (events, event_switches) = match locate(b"EVNT") {
        Some((count, offset)) => parse_events(data, count, offset)?,
        None => (Vec::new(), Vec::new()),
    };
    let mut stage_cameras = parse_camera_tables(data, locate, b"CAMR", b"AROB")?;
    let room_level = parse_camera_tables(data, locate, b"RCAM", b"RARO")?;
    if !room_level.cameras.is_empty() {
        stage_cameras.cameras = room_level.cameras;
    }
    if !room_level.arrows.is_empty() {
        stage_cameras.arrows = room_level.arrows;
    }
    let has_sea = actors.iter().any(|actor| actor.name == SEA_ACTOR);
    Ok(StageTables {
        placements,
        room_groups,
        stag,
        envr,
        colo,
        palettes,
        skies,
        actors,
        exits,
        events,
        event_switches,
        cameras: stage_cameras,
        name: String::new(),
        has_sea,
    })
}

/// The `EVNT` chunk's rows: `dStage_Event_dt_c` (`d_stage.h:329-345`) is a leading byte, a
/// 15-byte name and eight bytes at `+0x10`. Two of those matter to a stage entry: `mSpawnSwitchNo`
/// at `+0x13` is the switch `dEvent_exception_c::setStartDemo` tests and sets
/// (`d_event_manager.cpp:40-52`), and `field_0x14` is the spawn point the row belongs to
/// (`d_event.cpp:98-102`). The rest is camera/wipe data this port has no reader for.
fn parse_events(data: &[u8], count: u32, offset: u32) -> Result<(Vec<String>, Vec<u8>), DzsError> {
    let end = table_end(offset as usize, count as usize, EVENT_LEN)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut events = Vec::with_capacity(count as usize);
    let mut switches = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let at = offset as usize + index * EVENT_LEN + 1;
        if at + EVENT_NAME_LEN > data.len() {
            return Err(DzsError::BadTable);
        }
        let raw: [u8; EVENT_NAME_LEN] = read_array(data, at)?;
        let stop = raw
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(EVENT_NAME_LEN);
        events.push(String::from_utf8_lossy(&raw[..stop]).into_owned());
        // The `+0x13` byte sits inside the name field's alignment slack for a 15-byte name
        // (`+1` through `+15`), so it is read from the row rather than the name.
        switches.push(
            *data
                .get(offset as usize + index * EVENT_LEN + 0x13)
                .unwrap_or(&0xFF),
        );
    }
    Ok((events, switches))
}

fn parse_placements(data: &[u8], count: u32, offset: u32) -> Result<Vec<Placement>, DzsError> {
    let end = table_end(offset as usize, count as usize, MULT_LEN)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut placements = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let at = offset as usize + index * MULT_LEN;
        placements.push(Placement {
            trans: [read_f32(data, at)?, read_f32(data, at + 4)?],
            angle: read_i16(data, at + 8)?,
            room: read_u8(data, at + 0x0A)?,
            wave_max: read_u8(data, at + 0x0B)?,
        });
    }
    Ok(placements)
}

fn parse_room_groups(data: &[u8], count: u32, offset: u32) -> Result<Vec<Vec<u8>>, DzsError> {
    let end = table_end(offset as usize, count as usize, 4)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut room_groups = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let at = offset as usize + index * 4;
        let record = read_u32(data, at)? as usize;
        let record_end = record
            .checked_add(ROOM_GROUP_LEN)
            .ok_or(DzsError::BadRecord)?;
        if record_end > data.len() {
            return Err(DzsError::BadRecord);
        }
        let rooms = read_u32(data, record + 4)? as usize;
        let rooms_end = rooms
            .checked_add(usize::from(data[record]))
            .ok_or(DzsError::BadRecord)?;
        if rooms_end > data.len() {
            return Err(DzsError::BadRecord);
        }
        room_groups.push(
            data[rooms..rooms_end]
                .iter()
                .map(|byte| byte & ROOM_INDEX_MASK)
                .collect(),
        );
    }
    Ok(room_groups)
}

fn parse_records<T>(
    data: &[u8],
    count: u32,
    offset: u32,
    stride: usize,
    mut read: impl FnMut(&[u8], usize) -> Result<T, DzsError>,
) -> Result<Vec<T>, DzsError> {
    let end = table_end(offset as usize, count as usize, stride)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut records = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        records.push(read(data, offset as usize + index * stride)?);
    }
    Ok(records)
}

fn parse_stag(data: &[u8], offset: u32) -> Result<StageHeader, DzsError> {
    let end = table_end(offset as usize, 1, STAG_LEN)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let at = offset as usize;
    let type_and_schbit = read_u32(data, at + 0x0C)?;
    let enable_and_far = read_u32(data, at + 0x10)?;
    Ok(StageHeader {
        // tww/src/d/d_stage.cpp:1676-1677; d_stage.h:1035-1037.
        save_table: read_u8(data, at + 9)? >> 1,
        time_h: ((type_and_schbit >> 8) & 0xFF) as u8 as i8,
        stage_type: (type_and_schbit >> 16) & 7,
        schbit_sec: (type_and_schbit & 0xFF) as u8,
        schbit_enable: (enable_and_far >> 16) as u8,
        // tww/include/d/d_stage.h:66-76; wwhd/wwhd_src/include/d/d_stage.h:356.
        near_plane: read_f32(data, at)?,
        far_plane: read_f32(data, at + 4)?,
        camera_map_tool_id: read_u8(data, at + 0x08)?,
        particle_scene_no: read_u16(data, at + 0x0A)?,
    })
}

fn parse_palette(data: &[u8], at: usize) -> Result<PaletteEntry, DzsError> {
    Ok(PaletteEntry {
        actor_c0: read_array(data, at)?,
        actor_k0: read_array(data, at + 0x03)?,
        bg0_c0: read_array(data, at + 0x06)?,
        bg0_k0: read_array(data, at + 0x09)?,
        bg1_c0: read_array(data, at + 0x0C)?,
        bg1_k0: read_array(data, at + 0x0F)?,
        bg2_c0: read_array(data, at + 0x12)?,
        bg2_k0: read_array(data, at + 0x15)?,
        bg3_c0: read_array(data, at + 0x18)?,
        bg3_k0: read_array(data, at + 0x1B)?,
        fog: read_array(data, at + 0x1E)?,
        virt_idx: read_u8(data, at + 0x21)?,
        fog_start: read_f32(data, at + 0x24)?,
        fog_end: read_f32(data, at + 0x28)?,
    })
}

fn parse_exits(data: &[u8], count: u32, offset: u32) -> Result<Vec<StageExit>, DzsError> {
    let end = table_end(offset as usize, count as usize, EXIT_LEN)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut exits = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let at = offset as usize + index * EXIT_LEN;
        let name: [u8; 8] = read_array(data, at)?;
        let stop = name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(name.len());
        exits.push(StageExit {
            stage: String::from_utf8_lossy(&name[..stop]).into_owned(),
            start: read_u8(data, at + 8)?,
            room: read_u8(data, at + 9)?,
            wipe: read_u8(data, at + 0xA)?,
        });
    }
    Ok(exits)
}

fn parse_camera_tables(
    data: &[u8],
    locate: impl Fn(&[u8; 4]) -> Option<(u32, u32)>,
    camera: &[u8; 4],
    arrow: &[u8; 4],
) -> Result<StageCameras, DzsError> {
    Ok(StageCameras {
        cameras: match locate(camera) {
            Some((count, offset)) => parse_cameras(data, count, offset)?,
            None => Vec::new(),
        },
        arrows: match locate(arrow) {
            Some((count, offset)) => parse_arrows(data, count, offset)?,
            None => Vec::new(),
        },
    })
}

fn parse_cameras(data: &[u8], count: u32, offset: u32) -> Result<Vec<StageCameraEntry>, DzsError> {
    parse_records(data, count, offset, CAMERA_LEN, parse_camera)
}

fn parse_camera(data: &[u8], at: usize) -> Result<StageCameraEntry, DzsError> {
    let name: [u8; CAM_TYPE_LEN] = read_array(data, at)?;
    let stop = name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(CAM_TYPE_LEN);
    Ok(StageCameraEntry {
        cam_type: String::from_utf8_lossy(&name[..stop]).into_owned(),
        arrow_idx: read_u8(data, at + 0x10)?,
        field_0x11: read_u8(data, at + 0x11)?,
        field_0x12: read_u8(data, at + 0x12)?,
        field_0x13: read_u8(data, at + 0x13)?,
    })
}

fn parse_arrows(data: &[u8], count: u32, offset: u32) -> Result<Vec<StageArrowEntry>, DzsError> {
    parse_records(data, count, offset, ARROW_LEN, parse_arrow)
}

fn parse_arrow(data: &[u8], at: usize) -> Result<StageArrowEntry, DzsError> {
    Ok(StageArrowEntry {
        position: Vec3::new(
            read_f32(data, at)?,
            read_f32(data, at + 4)?,
            read_f32(data, at + 8)?,
        ),
        angle: [
            read_i16(data, at + 0x0C)?,
            read_i16(data, at + 0x0E)?,
            read_i16(data, at + 0x10)?,
        ],
        field_0x12: read_i16(data, at + 0x12)?,
    })
}

fn parse_actors(
    data: &[u8],
    count: u32,
    offset: u32,
    room: i8,
    scaled: bool,
) -> Result<Vec<StageActor>, DzsError> {
    let stride = if scaled { SCALED_ACTOR_LEN } else { ACTOR_LEN };
    let end = table_end(offset as usize, count as usize, stride)?;
    if end > data.len() {
        return Err(DzsError::BadTable);
    }
    let mut actors = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let at = offset as usize + index * stride;
        let name: [u8; ACTOR_NAME_LEN] = read_array(data, at)?;
        let stop = name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(ACTOR_NAME_LEN);
        actors.push(StageActor {
            name: String::from_utf8_lossy(&name[..stop]).into_owned(),
            parameters: read_u32(data, at + 0x08)?,
            pos: [
                read_f32(data, at + 0x0C)?,
                read_f32(data, at + 0x10)?,
                read_f32(data, at + 0x14)?,
            ],
            angle: [
                read_i16(data, at + 0x18)?,
                read_i16(data, at + 0x1A)?,
                read_i16(data, at + 0x1C)?,
            ],
            set_id: read_u16(data, at + 0x1E)?,
            room,
            scale: if scaled {
                // `fopAc_ac_c::create`'s scale, `f_op_actor.cpp:278`:
                // `actor->scale.set(prm->scale.x * 0.1f, ...)`, so the table's byte is a tenth
                // of the actor's scale.
                [
                    f32::from(data[at + 0x20]) * 0.1,
                    f32::from(data[at + 0x21]) * 0.1,
                    f32::from(data[at + 0x22]) * 0.1,
                ]
            } else {
                [1.0, 1.0, 1.0]
            },
        });
    }
    Ok(actors)
}

impl StageTables {
    pub fn actors(&self) -> &[StageActor] {
        &self.actors
    }

    pub fn event_names(&self) -> &[String] {
        &self.events
    }

    /// `dStage_Event_dt_c::mSpawnSwitchNo` (`d_stage.h:335`): the switch a stage entry through
    /// this event's spawn point tests and then sets (`d_event_manager.cpp:40-52`), so a start
    /// demo such as `sea`'s `awake` plays once per save rather than on every arrival.
    pub fn event_spawn_switch(&self, index: u8) -> Option<u8> {
        self.event_switches.get(usize::from(index)).copied()
    }

    /// The camera rows `dStage_dt_c::getCamera` answers with once the stage file is loaded. The
    /// stage loader decodes `CAMR` and then `RCAM` through the same `setCamera`
    /// (`d_stage.cpp:2158-2159`), so a stage file carrying both keeps the `RCAM` rows; `AROB`
    /// and `RARO` are read the same way at `d_stage.cpp:2161-2162`.
    pub fn cameras(&self) -> &StageCameras {
        &self.cameras
    }

    pub fn exit(&self, id: u8) -> Option<&StageExit> {
        self.exits.get(usize::from(id))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.name = name.to_owned();
        self
    }

    /// Room `ACTR` records (each room's `dzr/room.dzr`) are staged alongside the
    /// stage's own table (`dStage_actorInit` walks both). `d_s_room.cpp` mounts the
    /// room tables, so an actor written only into a room - the `Ls1` sister on the
    /// ship deck - must join the table the demo's `JSGFindObject` searches.
    pub fn with_room_actors(mut self, actors: &[StageActor]) -> Self {
        self.actors.extend_from_slice(actors);
        self
    }

    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    pub fn room_groups(&self) -> &[Vec<u8>] {
        &self.room_groups
    }

    pub fn placement(&self, room: u8) -> Option<&Placement> {
        self.placements.iter().find(|entry| entry.room == room)
    }

    pub fn load_set(&self, room: u8) -> &[u8] {
        self.room_groups
            .get(usize::from(room))
            .map_or(&[], |group| group.as_slice())
    }

    pub fn room_at(&self, x: f32, z: f32) -> u8 {
        if self.placements.is_empty() {
            return 0;
        }
        let cell = |value: f32| ((value + SEA_HALF_SPAN) / SEA_CELL_SIZE).floor() as i32;
        let column = cell(x);
        let row = cell(z);
        if !(SEA_CHART_MIN..=SEA_CHART_MAX).contains(&column)
            || !(SEA_CHART_MIN..=SEA_CHART_MAX).contains(&row)
        {
            return 0;
        }
        ((row - SEA_CHART_MIN) * SEA_CHART_SIDE + (column - SEA_CHART_MIN) + 1) as u8
    }

    pub fn wave_max(&self, room: u8) -> u8 {
        self.placement(room)
            .map_or(DEFAULT_WAVE_MAX, |entry| entry.wave_max)
    }

    pub fn has_sea_actor(&self) -> bool {
        self.has_sea
    }

    pub fn stag(&self) -> Option<StageHeader> {
        self.stag
    }

    pub fn boot_time(&self) -> f32 {
        match self.stag.map(|stag| stag.time_h) {
            Some(hours) if hours >= 0 => hours as f32 * TIME_H_SCALE,
            _ => BOOT_TIME,
        }
    }

    pub fn boot_sky(&self) -> Option<[f32; 4]> {
        self.env_sky(self.boot_time())
    }

    pub fn boot_sea_colors(&self) -> Option<([f32; 3], [f32; 3])> {
        self.env_sea_colors(self.boot_time())
    }

    /// The sky colour the Vrbox table gives at `time`, the two scheduled palettes
    /// blended the way `setLight` blends their `mVirtIdx` entries
    /// (`d_kankyo.cpp:1000-1020`).
    pub fn env_sky(&self, time: f32) -> Option<[f32; 4]> {
        let (first, second, blend) = self.env_palette_pair(time)?;
        let a = self.skies.get(usize::from(first.virt_idx))?;
        let b = self.skies.get(usize::from(second.virt_idx))?;
        let mix = |channel: usize| {
            (f32::from(a.sky[channel])
                + (f32::from(b.sky[channel]) - f32::from(a.sky[channel])) * blend)
                / 255.0
        };
        Some([mix(0), mix(1), mix(2), 1.0])
    }

    /// The `Virt` cloud colours at `time`: the edge (`mKumoColor`) and centre
    /// (`mKumoCenterColor`) the dome pass blends between by each cloud's
    /// distance falloff (`tww/src/d/d_kankyo.cpp:1040-1075`,
    /// `wwhd/wwhd_src/d/d_kankyo_rain_drawVrkumo.cpp` carries the same pair in
    /// the HD build), as sRGB byte triples.
    pub fn env_vrkumo_colors(&self, time: f32) -> Option<([u8; 3], [u8; 3])> {
        let (first, second, blend) = self.env_palette_pair(time)?;
        let a = self.skies.get(usize::from(first.virt_idx))?;
        let b = self.skies.get(usize::from(second.virt_idx))?;
        let mix = |x: [u8; 3], y: [u8; 3]| -> [u8; 3] {
            std::array::from_fn(|channel| {
                (f32::from(x[channel]) + (f32::from(y[channel]) - f32::from(x[channel])) * blend)
                    .round() as u8
            })
        };
        Some((mix(a.kumo, b.kumo), mix(a.center, b.center)))
    }

    /// Every `Virt` colour the vrbox draws read at `time` (`setLight`'s
    /// `kankyo_color_ratio_set` blends, `tww/src/d/d_kankyo.cpp:1000-1090`):
    /// sky, kasumi-front, dome-cloud edge with its alpha, and the fake sea.
    /// The HD build's `d_kankyo_6.cpp` carries the same blends.
    pub fn env_vrbox_colors(&self, time: f32) -> Option<VrboxColors> {
        let (first, second, blend) = self.env_palette_pair(time)?;
        let a = self.skies.get(usize::from(first.virt_idx))?;
        let b = self.skies.get(usize::from(second.virt_idx))?;
        let mix = |x: [u8; 3], y: [u8; 3]| -> [u8; 3] {
            std::array::from_fn(|channel| {
                (f32::from(x[channel]) + (f32::from(y[channel]) - f32::from(x[channel])) * blend)
                    .round() as u8
            })
        };
        Some(VrboxColors {
            sky: mix(a.sky, b.sky),
            kasumi: mix(a.kasumi, b.kasumi),
            kumo: mix(a.kumo, b.kumo),
            kumo_alpha: (f32::from(a.kumo_alpha)
                + (f32::from(b.kumo_alpha) - f32::from(a.kumo_alpha)) * blend)
                .round() as u8,
            uso_umi: mix(a.uso_umi, b.uso_umi),
        })
    }

    /// `bg1`'s colour and light colour at `time`, the sea's ambient/diffuse pair.
    pub fn env_sea_colors(&self, time: f32) -> Option<([f32; 3], [f32; 3])> {
        let palette = self.env_palette(time)?;
        Some((bytes_to_unit(palette.bg1_c0), bytes_to_unit(palette.bg1_k0)))
    }

    /// The two palettes `setLight_palno_get` selects for `time` and the blend
    /// between them (`d_kankyo.cpp:676-702`): the schedule row names two
    /// `pselect` entries, `EnvR` names the `Colo` record, and `Colo` names the
    /// two `Pale` entries.
    pub fn env_palette_pair(&self, time: f32) -> Option<(PaletteEntry, PaletteEntry, f32)> {
        let (begin, end, first, second) = SCHEDULE
            .iter()
            .copied()
            .find(|(begin, end, _, _)| time >= *begin && time <= *end)?;
        let envr = self.envr.first()?;
        let pselect = self.colo.get(usize::from(envr[0]))?;
        let a = *self
            .palettes
            .get(usize::from(pselect[usize::from(first)]))?;
        let b = *self
            .palettes
            .get(usize::from(pselect[usize::from(second)]))?;
        let blend = if end > begin {
            ((time - begin) / (end - begin)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Some((a, b, blend))
    }

    /// One blended palette at `time`.
    pub fn env_palette(&self, time: f32) -> Option<PaletteEntry> {
        let (a, b, blend) = self.env_palette_pair(time)?;
        Some(a.blend(b, blend))
    }

    /// The stage palette's `BG0`..`BG3` colour and light registers at `time`,
    /// the banks `setLight_bg` (`tww/src/d/d_kankyo.cpp:1093-1300`) hands to
    /// each material's TEV registers.
    pub fn env_registers(&self, time: f32) -> Option<([[u8; 3]; 4], [[u8; 3]; 4])> {
        let (a, b, blend) = self.env_palette_pair(time)?;
        let mix = |first: [u8; 3], second: [u8; 3]| -> [u8; 3] {
            std::array::from_fn(|channel| {
                (f32::from(first[channel])
                    + (f32::from(second[channel]) - f32::from(first[channel])) * blend)
                    .round() as u8
            })
        };
        let colors = [
            mix(a.bg0_c0, b.bg0_c0),
            mix(a.bg1_c0, b.bg1_c0),
            mix(a.bg2_c0, b.bg2_c0),
            mix(a.bg3_c0, b.bg3_c0),
        ];
        let lights = [
            mix(a.bg0_k0, b.bg0_k0),
            mix(a.bg1_k0, b.bg1_k0),
            mix(a.bg2_k0, b.bg2_k0),
            mix(a.bg3_k0, b.bg3_k0),
        ];
        Some((colors, lights))
    }
}

impl PaletteEntry {
    /// Linear blend of every colour field, the fog distances included.
    fn blend(self, other: Self, t: f32) -> Self {
        let color = |a: [u8; 3], b: [u8; 3]| -> [u8; 3] {
            std::array::from_fn(|channel| {
                (f32::from(a[channel]) + (f32::from(b[channel]) - f32::from(a[channel])) * t)
                    .round() as u8
            })
        };
        Self {
            actor_c0: color(self.actor_c0, other.actor_c0),
            actor_k0: color(self.actor_k0, other.actor_k0),
            bg0_c0: color(self.bg0_c0, other.bg0_c0),
            bg0_k0: color(self.bg0_k0, other.bg0_k0),
            bg1_c0: color(self.bg1_c0, other.bg1_c0),
            bg1_k0: color(self.bg1_k0, other.bg1_k0),
            bg2_c0: color(self.bg2_c0, other.bg2_c0),
            bg2_k0: color(self.bg2_k0, other.bg2_k0),
            bg3_c0: color(self.bg3_c0, other.bg3_c0),
            bg3_k0: color(self.bg3_k0, other.bg3_k0),
            fog: color(self.fog, other.fog),
            virt_idx: if t < 0.5 {
                self.virt_idx
            } else {
                other.virt_idx
            },
            fog_start: self.fog_start + (other.fog_start - self.fog_start) * t,
            fog_end: self.fog_end + (other.fog_end - self.fog_end) * t,
        }
    }
}

fn bytes_to_unit(bytes: [u8; 3]) -> [f32; 3] {
    [
        bytes[0] as f32 / 255.0,
        bytes[1] as f32 / 255.0,
        bytes[2] as f32 / 255.0,
    ]
}

fn table_end(offset: usize, count: usize, stride: usize) -> Result<usize, DzsError> {
    count
        .checked_mul(stride)
        .and_then(|bytes| offset.checked_add(bytes))
        .ok_or(DzsError::BadTable)
}

fn read_u32(data: &[u8], at: usize) -> Result<u32, DzsError> {
    let bytes = data.get(at..at + 4).ok_or(DzsError::Truncated)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_f32(data: &[u8], at: usize) -> Result<f32, DzsError> {
    let bytes = data.get(at..at + 4).ok_or(DzsError::Truncated)?;
    Ok(f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_i16(data: &[u8], at: usize) -> Result<i16, DzsError> {
    let bytes = data.get(at..at + 2).ok_or(DzsError::Truncated)?;
    Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
}

fn read_u16(data: &[u8], at: usize) -> Result<u16, DzsError> {
    let bytes = data.get(at..at + 2).ok_or(DzsError::Truncated)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn read_u8(data: &[u8], at: usize) -> Result<u8, DzsError> {
    data.get(at).copied().ok_or(DzsError::Truncated)
}

fn read_array<const N: usize>(data: &[u8], at: usize) -> Result<[u8; N], DzsError> {
    let bytes = data.get(at..at + N).ok_or(DzsError::Truncated)?;
    let mut out = [0_u8; N];
    out.copy_from_slice(bytes);
    Ok(out)
}
