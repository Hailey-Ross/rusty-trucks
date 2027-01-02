-- These flags come from the compiled Rust VM, NEVER from a Lua version marker.
-- An older VM loading this wrapper therefore reports an empty capability set.
sdk.capabilities = sdk._native_capabilities or {}
sdk._native_capabilities = nil

local submit = sdk._submit
sdk._submit = nil
local assets_objects = sdk._assets_objects
sdk._assets_objects = nil
local raycast_host = sdk._raycast
sdk._raycast = nil
local velocity_at_host = sdk._velocity_at
sdk._velocity_at = nil
local effective_inv_mass_host = sdk._effective_inv_mass
sdk._effective_inv_mass = nil
local text_get_host = sdk._text_get
sdk._text_get = nil
local text_language_host = sdk._text_language
sdk._text_language = nil
local spring_ray_host = sdk._spring_ray
sdk._spring_ray = nil
local local_ang_accel_impulse_host = sdk._local_ang_accel_impulse
sdk._local_ang_accel_impulse = nil

function sdk.log(text) submit{kind="log",text=text} end

sdk.ui = { version = 1 }
function sdk.ui.menu(key, options) submit{kind="ui_menu",key=key,options=options} end
function sdk.ui.remove_menu(key) submit{kind="ui_remove_menu",key=key} end
function sdk.ui.text(key, text) submit{kind="overlay",key=key,text=text} end
function sdk.ui.multiplayer_debug(key, text) submit{kind="multiplayer_debug",key=key,text=text} end
-- Persistent screen-space rectangles and text; update an existing key in place.
function sdk.ui.canvas(key, options)
    options = options or {}
    -- An empty Lua table is not a JSON array. Omit it to use the native default.
    local copy = {}; for k,v in pairs(options) do copy[k]=v end
    if type(copy.items)=="table" and next(copy.items)==nil then copy.items=nil end
    submit{kind="ui_canvas",key=key,options=copy}
end
function sdk.ui.remove(key) submit{kind="ui_remove",key=key} end
-- One line in the HUD's central message (where the chase shows "ZAP!"): a HUD language id or plain text.
function sdk.ui.central_message(text, seconds) submit{kind="ui_central_message",text=text,seconds=seconds} end
-- Show (true) or hide (false) the alerts over peds that warn or chase the player; released when the mod stops.
function sdk.ui.chase_alerts(enabled) submit{kind="ui_chase_alerts",enabled=enabled} end

sdk.particles = { version = 1 }
function sdk.particles.spawn(key, effect, position) submit{kind="particle_spawn",key=key,effect=effect,position=position} end
function sdk.particles.stop(key) submit{kind="particle_stop",key=key} end
function sdk.particles.define(effect, fields) submit{kind="particle_define",effect=effect,fields=fields or {}} end

sdk.physics = {}
function sdk.physics.spawn(key, body) submit{kind="physics_spawn",key=key,body=body} end
function sdk.physics.remove(key) submit{kind="physics_remove",key=key} end
function sdk.physics.force(key, force, point) submit{kind="physics_force",key=key,force=force,point=point} end
function sdk.physics.impulse(key, impulse, point) submit{kind="physics_impulse",key=key,impulse=impulse,point=point} end
function sdk.physics.torque(key, torque) submit{kind="physics_torque",key=key,torque=torque} end
function sdk.physics.torque_impulse(key, torque) submit{kind="physics_torque_impulse",key=key,torque=torque} end
function sdk.physics.set_linvel(key, linvel) submit{kind="physics_set_linvel",key=key,linvel=linvel} end
function sdk.physics.set_angvel(key, angvel) submit{kind="physics_set_angvel",key=key,angvel=angvel} end
function sdk.physics.set_pose(key, position, rotation) submit{kind="physics_set_pose",key=key,position=position,rotation=rotation} end
function sdk.physics.revolute(key, joint)
    submit{
        kind="physics_revolute",
        key=key,
        body_a=joint.body_a,
        body_b=joint.body_b,
        anchor_a=joint.anchor_a or {0,0,0},
        anchor_b=joint.anchor_b or {0,0,0},
        axis=joint.axis or {0,1,0},
        limits=joint.limits,
        contacts_enabled=joint.contacts_enabled ~= false,
    }
end
function sdk.physics.joint_motor(key, motor) submit{kind="physics_joint_motor",key=key,motor=motor} end
function sdk.physics.prismatic(key, joint)
    submit{
        kind="physics_prismatic",
        key=key,
        body_a=joint.body_a,
        body_b=joint.body_b,
        anchor_a=joint.anchor_a or {0,0,0},
        anchor_b=joint.anchor_b or {0,0,0},
        axis=joint.axis or {0,-1,0},
        limits=joint.limits,
        contacts_enabled=joint.contacts_enabled ~= false,
    }
end
function sdk.physics.joint_spring(key, spring)
    submit{
        kind="physics_joint_spring",
        key=key,
        spring={
            target_position=spring.position or spring.target_position or 0,
            stiffness=spring.stiffness,
            damping=spring.damping,
            max_force=spring.max_force,
        },
    }
end
function sdk.physics.remove_joint(key) submit{kind="physics_remove_joint",key=key} end
function sdk.physics.add_collider(key, opts)
    opts = opts or {}
    submit{
        kind="physics_add_collider",
        key=key,
        shape=opts.shape,
        position=opts.position or {0,0,0},
        friction=opts.friction or 0.7,
    }
end
-- JSON null reaches Lua as truthy userdata unless the host maps it to nil first.
local function as_table(v) if type(v) == 'table' then return v end return nil end
local function as_number(v) if type(v) == 'number' then return v end return nil end
function sdk.physics.read(key)
    local owned = (as_table(sdk.snapshot.physics) or {}).bodies or {}
    if type(owned) ~= 'table' then return nil end
    return owned[key]
end
--- Sync raycast. opts.filter is "all" (default) or "ground".
function sdk.physics.raycast(origin, direction, opts)
    opts = opts or {}
    return as_table(raycast_host(origin, direction, {
        max_distance=opts.max_distance or 100,
        filter=opts.filter or "all",
        exclude=opts.exclude or {},
    }))
end
function sdk.physics.velocity_at(key, point)
    return as_table(velocity_at_host(key, point))
end
function sdk.physics.effective_inv_mass(key, point, direction)
    return as_number(effective_inv_mass_host(key, point, direction))
end
--- Bullet/Rapier ray spring-damper. Applies impulse immediately; returns load/contact.
function sdk.physics.spring_ray(key, opts)
    opts = opts or {}
    return as_table(spring_ray_host(key, {
        local_origin = opts.local_origin or {0,0,0},
        local_direction = opts.local_direction or {0,-1,0},
        rest_length = opts.rest_length or 0.25,
        max_travel = opts.max_travel or opts.rest_length or 0.25,
        contact_radius = opts.contact_radius or 0,
        stiffness = opts.stiffness or 30,
        compression = opts.compression or opts.damping or 4,
        relaxation = opts.relaxation or opts.damping or 4,
        max_force = opts.max_force or 6000,
        dt = opts.dt or (1/120),
    }))
end
--- World torque impulse for body-local angular acceleration over dt (assists).
function sdk.physics.local_ang_accel_impulse(key, local_accel, dt)
    return as_table(local_ang_accel_impulse_host(key, local_accel, dt or (1/120)))
end
function sdk.physics.contacts()
    return (as_table(sdk.snapshot.physics) or {}).contacts or {}
end
function sdk.physics.touching()
    return (as_table(sdk.snapshot.physics) or {}).touching or {}
end

sdk.graphics = { version = 4 }
-- Root is BODY-LOCAL when bound, WORLD when unbound. Values replace rather
-- than accumulate. Quaternions use {x,y,z,w}; angles/rates are radians.
function sdk.graphics.set_transform(key, options)
    submit{kind="graphics_transform",key=key,options=options or {}}
end
-- Named nodes are scoped to this mesh instance. Defaults to authored-pose
-- deltas; relative=false explicitly selects an absolute parent-local pose.
function sdk.graphics.node_transform(key, node, options)
    submit{kind="graphics_node",key=key,node=node,options=options or {}}
end
function sdk.graphics.reset_node(key, node)
    submit{kind="graphics_reset_node",key=key,node=node}
end
function sdk.physics.debug_colliders(enabled)
    submit{kind="physics_debug",enabled=enabled == true}
end
function sdk.graphics.mesh(key, opts)
    opts = opts or {}
    submit{
        kind="graphics_mesh",
        deform_nodes=(type(opts.deform_nodes)=="table" and next(opts.deform_nodes)) and opts.deform_nodes or nil,
        key=key,
        path=opts.path or "",
        body=opts.body,
        position=opts.position,
        rotation=opts.rotation,
        scale=opts.scale or {1,1,1},
        color=opts.color or {0.85,0.85,0.9},
        opacity=opts.opacity or 1,
        visible=opts.visible ~= false,
    }
end
function sdk.graphics.remove(key) submit{kind="graphics_remove",key=key} end
function sdk.graphics.set_visible(key, visible) submit{kind="graphics_visibility",key=key,visible=visible and true or false} end
-- Water look layer (ripple_scale, reflection_blur, reflection_tint, third_wave, body_calming, wave_rate,
-- scroll_rate, seamless_clock, flowing_water, flowing_ripple_scale, shallow_splash, ocean_swell, ocean_swell_length,
-- ocean_swell_speed, fountain_water, fountain_tile, fountain_waves, cascade_rate, cascade_foam, enabled); nil restores the player's look. One mod at a time; released on disable.
function sdk.graphics.water_look(patch) submit{kind="water_look",patch=patch} end
-- NIS fisheye lens (curve, zoom, vignette_radius, vignette_offset, vignette_lift, vignette_strength, enabled); nil restores
-- retail's. One mod at a time; released on disable.
function sdk.graphics.nis_fisheye(patch) submit{kind="nis_fisheye",patch=patch} end
-- Extension 3: procedural mesh buffers and scene lights. No gameplay semantics.
function sdk.graphics.mesh_buffer(key, opts)
    opts = opts or {}
    submit{kind="graphics_mesh_buffer",key=key,options={
        body=opts.body, position=opts.position, rotation=opts.rotation,
        scale=opts.scale or {1,1,1},
        blend=opts.blend ~= false, unlit=opts.unlit ~= false,
        visible=opts.visible ~= false,
        depth_bias=opts.depth_bias or 0,
        texture=opts.texture, capture=opts.capture,
        tint=opts.tint or {1,1,1},
    }}
end
local function mesh_buffer_payload(data)
    data = data or {}
    -- Empty Lua tables are maps, not arrays. Build a clean payload and omit empties.
    local payload = {}
    if data.positions and #data.positions > 0 then
        local positions = {}
        for _, p in ipairs(data.positions) do
            positions[#positions+1] = {p[1], p[2], p[3]}
        end
        payload.positions = positions
    end
    if data.indices and #data.indices > 0 then
        local indices = {}
        for _, idx in ipairs(data.indices) do
            indices[#indices+1] = math.max(0, math.floor(idx))
        end
        payload.indices = indices
    end
    if data.uvs and #data.uvs > 0 then
        local uvs = {}
        if type(data.uvs[1]) == "table" then
            for _, uv in ipairs(data.uvs) do
                uvs[#uvs+1] = uv[1]; uvs[#uvs+1] = uv[2]
            end
        else
            for _, v in ipairs(data.uvs) do uvs[#uvs+1] = v end
        end
        if #uvs > 0 then payload.uvs = uvs end
    end
    if data.colors and #data.colors > 0 then
        local colors = {}
        if type(data.colors[1]) == "table" then
            for _, c in ipairs(data.colors) do
                colors[#colors+1] = c[1]; colors[#colors+1] = c[2]
                colors[#colors+1] = c[3]; colors[#colors+1] = c[4]
            end
        else
            for _, v in ipairs(data.colors) do colors[#colors+1] = v end
        end
        if #colors > 0 then payload.colors = colors end
    end
    if data.normals and #data.normals > 0 then
        local normals = {}
        for _, n in ipairs(data.normals) do
            normals[#normals+1] = {n[1], n[2], n[3]}
        end
        payload.normals = normals
    end
    return payload
end
function sdk.graphics.mesh_buffer_write(key, data)
    submit{kind="graphics_mesh_buffer_write",key=key,data=mesh_buffer_payload(data)}
end
function sdk.graphics.mesh_buffer_append(key, data)
    submit{kind="graphics_mesh_buffer_append",key=key,data=mesh_buffer_payload(data)}
end
function sdk.graphics.light(key, opts)
    opts = opts or {}
    submit{kind="graphics_light",key=key,options={
        kind=opts.kind or "point", body=opts.body, position=opts.position,
        offset=opts.offset or {0,0,0}, direction=opts.direction,
        color=opts.color or {1,1,1},
        intensity=opts.intensity or 1000, range=opts.range or 10,
        inner_angle=opts.inner_angle or 0.4, outer_angle=opts.outer_angle or 0.7,
    }}
end

-- Audio extension 1 (backward-compatible with API 2).
-- Keys and assets are scoped to the calling mod. WAV: PCM16, mono/stereo.
-- play replaces the same key; update NEVER restarts playback.
sdk.audio = { version = 1 }
function sdk.audio.preload(path) submit{kind="audio_preload",path=path} end
function sdk.audio.play(key, opts)
    opts = opts or {}
    submit{kind="audio_play",key=key,options={
        path=opts.path, body=opts.body, position=opts.position,
        offset=opts.offset or {0,0,0}, loop=opts.loop == true,
        volume=opts.volume or 1, pitch=opts.pitch or 1,
        spatial=opts.spatial ~= false, spatial_scale=opts.spatial_scale or 0.1,
        paused=opts.paused == true, fade_in=opts.fade_in or 0.01,
        -- Audio extension 3 (capability audio >= 3): the game's native mixer, the default (nil);
        -- native = false keeps the Bevy voice, native = true requires the native mixer.
        native=opts.native, falloff=opts.falloff, reverb=opts.reverb, group=opts.group,
    }}
end
function sdk.audio.update(key, opts)
    opts = opts or {}
    submit{kind="audio_update",key=key,options={
        volume=opts.volume,pitch=opts.pitch,paused=opts.paused,
        position=opts.position,offset=opts.offset,
    }}
end
function sdk.audio.stop(key, fade_out)
    submit{kind="audio_stop",key=key,fade_out=fade_out or 0.03}
end
function sdk.audio.stop_all() submit{kind="audio_stop_all"} end
-- Audio extension 2 (capability audio >= 2): the game's own native audio. Keys are scoped to the
-- calling mod (32 handles per mod, 128 in all, 16 posts per frame); everything is released and
-- every global restored when the mod stops, fails or reloads, and posts end at a map change.
sdk.audio.version = 4
-- Post to a retail class (e.g. 'c_emitter') with up to 32 payload words; a key's post replaces
-- its last one. Applied at the start of the next audio pass.
function sdk.audio.post(key, class, words) submit{kind="audio_post",key=key,class=class,words=words or {}} end
function sdk.audio.redeliver(key, words) submit{kind="audio_redeliver",key=key,words=words or {}} end
function sdk.audio.release(key) submit{kind="audio_release",key=key} end
-- value nil restores the value seen before this mod's first write. The first mod to set a global owns it.
function sdk.audio.set_global(name, value) submit{kind="audio_set_global",name=name,value=value} end
-- Replace this mod's watch lists: {globals={'name',...}, mixmap={{slot='player', object=0, instance=0, output=4},...}}.
function sdk.audio.watch(opts)
    opts = opts or {}
    submit{kind="audio_watch",globals=opts.globals or {},mixmap=opts.mixmap or {}}
end
local function audio_mine() return as_table((as_table(sdk.snapshot.audio) or {})[sdk.mod_id]) or {} end
-- {live=bool, class=name} for one of this mod's posts (live false after a map change or an audio restart).
function sdk.audio.handle(key) return ((audio_mine().handles) or {})[key] end
-- A watched global's value after the last audio pass (or the value this mod set).
function sdk.audio.global(name)
    local m = audio_mine()
    local v = ((m.watch or {}).globals or {})[name]
    if v == nil then v = (m.set_globals or {})[name] end
    return v
end
-- A watched MixMap output after the last pass: {level=0..32767, raw=0..65535, pitch=4096 = 1.0, half=raw word}.
function sdk.audio.mixmap(slot, object, instance, output)
    for _, row in ipairs(((audio_mine().watch) or {}).mixmap or {}) do
        if row.slot == slot and row.object == (object or 0) and row.instance == (instance or 0) and row.output == output then return row end
    end
    return nil
end
-- Audio events (capability audio_events): subscribe{tags={'pop','land',...}} (empty = every row),
-- subscribe(nil) stops. Tags: pop, land, grind_start, grind_end, footstep, horn, alarm, tazer,
-- body_fall, emitter, zone_change, speech, body_impact (a skater's body region hit: region, impact, tier,
-- material, position). Observe only, one frame late; at most 256 rows a frame.
function sdk.audio.subscribe(opts)
    if opts == nil then submit{kind="audio_subscribe"} else submit{kind="audio_subscribe",tags=opts.tags or {}} end
end
local audio_events_serial = nil
-- The rows of the last frame not returned yet: {kind, source, class, slot, id, owner, tag}.
function sdk.audio.events()
    local e = as_table(audio_mine().events)
    if not e or e.serial == audio_events_serial then return {} end
    audio_events_serial = e.serial
    return as_table(e.rows) or {}
end
-- {native=bool, map_epoch, generation, restarts, overlays={ids}, conflicts, map={stem, district, ems, sources}, limits, tags}
function sdk.audio.info() return as_table(sdk.snapshot.audio_info) or {native=false} end
-- Rules (capability audio_events >= 2): mute / replace / layer the game's own sounds at their post
-- sites, the same frame: rule(key, {match={tag="pop"}, action="replace", play={path="pop.wav"}});
-- rule(key, nil) removes it. Removed when the mod stops.
function sdk.audio.rule(key, rule) submit{kind="audio_rule",key=key,rule=rule} end
-- Audio extension 4 (capability audio >= 4). MixMap inputs: drive one input (0..15) of a retail
-- MixMap controller (slot name, object, instance; e.g. 'global', 2, 0 = Master) with an integer
-- word (opts.float = true: an f32 input); nil releases it (the input's value before the first
-- write comes back). The first mod to write an input owns it; 16 per mod, 64 in all.
function sdk.audio.set_mixmap_input(slot, object, instance, input, value, opts)
    submit{kind="audio_set_mixmap_input",slot=slot,object=object,instance=instance,input=input,value=value,float=(opts and opts.float) or false}
end
-- The inputs this mod writes: {{slot=, object=, instance=, input=, value=}, ...}.
function sdk.audio.mixmap_inputs() return (audio_mine().inputs) or {} end
-- Seed the audio random state (every audio generator, from the next audio pass) for reproducible
-- tests; nil releases it (the generators get back their states from the first seed). One owner.
function sdk.audio.seed(n) submit{kind="audio_seed",seed=n} end
-- Tuning writes (capability audio_tuning): patch a typed tuning domain ("player", "world", "bus",
-- "reverb") while this mod runs; applied between audio passes; nil restores this mod's patch of
-- the domain (everything is restored when the mod stops). The first mod to write a field owns it.
function sdk.audio.set_tuning(domain, patch) submit{kind="audio_set_tuning",domain=domain,patch=patch} end
-- Read a domain (or a path inside it, "traffic_engine/c04_taxi01") as the game uses it now:
-- the value arrives as sdk.commands.result(key).value.
function sdk.audio.tuning(key, domain, path)
    sdk.engine.inspect(key, "audio_tuning:" .. domain .. (path and ("/" .. path) or ""))
end
-- The tuning fields this mod owns, as applied at the last audio pass ("world_tuning/traffic_engine/...").
function sdk.audio.tuned() return (audio_mine().tuning) or {} end
-- The game's own front-end sounds (retail `fe` records by name, played as the game's UI plays them).
function sdk.audio.frontend(name) submit{kind="audio_frontend",name=name} end
-- The teleport effect (screen static + the skater's teleport crackle) at amount 0..1; send it every frame to hold it.
function sdk.audio.teleport_effect(amount) submit{kind="audio_teleport_effect",amount=amount} end

-- World tuning (capability world_tuning): patch the living world ("living_world": npc_draw_distance, npc_grind_disttocog,
-- skater_fade, skater_line_chain, skater_path, ped_fade, skater_clips, skater_blend_seconds, skater_stance, skater_stance_events, ped_obstacles, npc_skater_props, ped_vehicle_contact, npc_tricks, skater_trick_profiles, npc_simulated, skaters, pedestrians, vehicles = {enabled, density 0..4, pool 0..64 (peds / cars: most alive at once), range_scale 0.25..4 (peds / cars: spawn ring and cull together)}, ambient_skaters, free_play), challenge presentation ("challenges": meter_red_fraction 0..1 (0.6), meter_refresh_ticks 1..60 (5), reel_enabled (true), reel_slots 1..16 (4), reel_transition_seconds 0..5 (1.0); the park tutorials' goals: park_axis_cosine -1..1 (0.999), park_height 0..100 m (0.15)), dynamic props ("props": default / by_template prop tuning, collision_box)
-- or prop carrying ("carry": grab_bit, placement_bit, grab_range, push_speed, pull_speed, side_speed,
-- turn_rate, grip_reach, linear_clamp, yaw_clamp, relatch, slew_per_tick, yaw_rate_feedback, linear_controller, yaw_controller,
-- lever_rotation, lever_yaw, mass_speed, inertia_yaw_gain, let_go_distance, drop_board, follow_step, hold_angle_limit, hold_max_angle_to_horizontal, hold_box_extents,
-- record_272_speed_scale, grab_end_exclusion, hand_ik_enter, hand_ik_curve, hand_ik_rate, hand_ik_reach, root_yaw_gain, commanded_material, upright_cos, apply_at_com,
-- yaw_replaces_torque, ignore_vertical, wake_on_command, by_template[<MOBJ template>] = {material_held, material_free,
-- material_free_upright, upright_pair, restitution, record_272, linear_drag, angular_drag, mass,
-- maximum_linear_velocity, maximum_angular_velocity, inertia_scale, inertia_offset})
-- or the traffic cars ("vehicles": entities = {new = existing} adds a car type copied from an existing one,
-- spawn_tables = {category = {entity, ...}} replaces what a census category spawns ({} = none), models = {entity =
-- livingworld_models record}, glbs = {model record = GLB path ("mods://<folder>/car.glb")}, shapes = {model record =
-- {base = existing record, bounds = {min, max}, wheel_radius, collision = "mods://<folder>/body.glb", grab_edge =
-- {points}, grind_edges = {{points}, ...}, colors = {{r, g, b}, ...},
-- finishes = {0 matte .. 1 glossy, ...} (one per car, repeat one to see it more)}}, materials = {name in a GLB material's attrib_material extra =
-- {base = "character.livingworld_vehicles" (body) or "character.livingworld_vehicles_glass", sunlight = {r, g, b}, shade, glint = {r, g, b},
-- glint_sharpness (retail 5, higher = smaller), reflection_edge (retail 5, lower = more reflections)}}, environments =
-- {id in a GLB material's environment extra = "mods://<folder>/sky.png", six square faces stacked: +x -x +y -y +z -z}, paint_gain, retail 1; names as in vehicles.json,
-- sdk.engine.inspect(key, "world_tuning:vehicles") lists the live tables; cars already on the road keep theirs)
-- or the mod's own roads ("roads": roads = {name = {from = node, to = node, points = {{x, y, z}, ...} 2..256,
-- lanes 1..4 each way (1), lane_width 2..8 m (3.5), speed_limit 1..60 m/s (11), two_way (true), traffic =
-- {cars = 0..16, categories = {"sedans", "taxis", ...} (any when empty)}: cars kept on the road of its own, placed
-- inside the spawn ring and scaled by the traffic density; without it only the map census's cars reach it}}, district =
-- the district whose map roads to start from ("" none; absent: the map's own); a node "map:nearest" (a free end of
-- the map junction nearest that road end, within 40 m) or "map:<id>" (sdk.world.tuning(key, "roads").map_junctions
-- lists the ids) joins one of the map's own unsignalled junctions; roads sharing
-- a node name meet in a junction there, a node with one road is a dead end; the cars start over on the new
-- network; sdk.engine.inspect(key, "world_tuning:roads") gives the segment and junction counts)
-- or the dynamic shadow floor on the baked world ("shadows": world_floor =
-- {r, g, b}, each 0..1, retail {0.05, 0.09, 0.13}; prop_floor 0..1, how dark props get in a building's shade,
-- and prop_window, meters around the camera, both from the disc, retail 0.06 and 28.8; self_bias = {near, mid, far}, the sun shadow's bias per cascade as a height in meters, retail 0.03, 0.06, 0.144) or the district backdrop ("backdrop": visible,
-- retail true: Industrial's sea, far sea planes, tree walls; proxy_terrain, retail true: the far-proxy hills
-- under Industrial's south tree wall) or the checkpoint respawn ("respawn": air_timeout_ticks, retail 300 =
-- 5 s of 1/60 s ticks in the air before the skater is sent to the last checkpoint, 1..216000) or the
-- auto-exposure meter ("exposure": meter_weights, retail {0.3, 0.4, 0.3}; meter_scale, retail 2.515) or the bloom
-- ("bloom": enabled; threshold, disc 0.4, -1..1; saturation, disc 0, -1..4; gains, disc {3.0, 0.1, 0.5}, each 0..16; ghosts, the
-- six lens ghosts from the disc, {{r, g, b, scale}, ...}, each 0..16; radial_blur, 0, 0..1, a camera scene sets its own) or the
-- out-of-bounds static ("oob_static": enabled, default true; texture_size, retail 64, 1..512; threshold, retail 128,
-- 0..255: a random byte above it is white; steps_per_second, 30, 0..240; phase_steps, retail {0.045, 0.06}, each 0..4;
-- tilings, retail {{10, 5.625}, {11, 6.625}}, each 0..256; gain, retail 2, and offset, retail -2, each -16..16:
-- speck = gain * noise + offset, clamped to 0..1) or the skater
-- fade-in after every placement ("ghost": enabled, default false; fade_in_seconds, retail 1.0, 0..60; hold_alpha,
-- retail 0.5, 0..1) or the world decals ("decals": opacity, retail 1.0, 0..1: strength of every decal over
-- its surface, applied at once) or the park videoscreens' live feed ("video_screens": enabled, default true;
-- width / height in pixels, 16..2048; rate_hz, 1..240; max_distance in m, 1..10000) or the props' impact sounds
-- ("prop_sounds": enabled, retail true; types = { [prop type key, e.g. "dumpster"] = { material / secondary 0..143,
-- use_contact_material, impact_min / impact_max m/s, cooldown 0..600 evaluations, speed_attenuation /
-- spin_attenuation above 0, patch 0..1000 (the loop banks' sound set), loop_max_kmh above 0 } } over the type's
-- retail record) or controller rumble ("rumble": rate_scale (1/60), drop_below (0.001), headroom (0.2), the wireless
-- curve pad_low {1.2, 0.02} and pad_high {1.05, 0.05}, the wired curve other_scale (0.7); retail values, each 0..100)
-- or the grind rail query ("rails": prop_radius 0..1000 m (15), cap 1..256 records (40), props / cars, whether the
-- moving props' and the traffic cars' rails are grindable (true)) or the props traffic cars stop for ("car_props":
-- enabled, road_gate (only props on a road), min_mass 0..100000 kg (5.5), radius_scale 0..10 (0.5 x the smallest
-- box dimension), corners (the footprint corners too); retail values) while this mod
-- runs; nil restores
-- this mod's patch of the domain, everything is restored when the mod stops. First writer wins.
sdk.world = { version = 1 }
function sdk.world.set_tuning(domain, patch) submit{kind="world_set_tuning",domain=domain,patch=patch} end
-- Read a domain as the game uses it now: the value arrives as sdk.commands.result(key).value.
function sdk.world.tuning(key, domain) sdk.engine.inspect(key, "world_tuning:" .. domain) end
-- Five more set_tuning domains:
-- "hud_meters" (sdk.capabilities.hud_meters >= 1): trick_analyzer, manual_meter (true / false), the pause menu's
-- On-Screen Help meters. A field left out is not touched; the player can still switch them. When the mod stops, a
-- meter goes back to what it was unless it no longer holds the mod's value. doc 31, Trick analyzer.
--   sdk.world.set_tuning("hud_meters", {manual_meter = true})
-- With sdk.capabilities.hud_meters >= 2 also the trick analyzer's stick trace: trace_hold_ticks 1..36000 (180: how long
-- it stays, 1/60 s), trace_scale 0..1000 (50), trace_half_width 0..100 (2), trace_still_distance 0..2 (0.01) and
-- trace_still_limit 1..200 (5: that many still samples end it).
-- "cloth" (sdk.capabilities.cloth >= 1): enabled, max_per_character 0..16 (4), gravity -100..100 (-2), slack 0..10
-- (0.057), iterations 1..16 (1), squash_y / squash_n 0.01..100 (0.375 / 1.5), driver_keep 0..1 (1; 0 = rigid),
-- dt_frames 1..240 (30), wind_phase / wind_frequency (each -1000..1000), wind_amplitude (each -1..1) and wind_axes,
-- all {x, y, z}, no wind by default. doc 54, Mods.
--   sdk.world.set_tuning("cloth", {gravity = -5, wind_axes = {true, false, false}})
-- "dirt" (sdk.capabilities.dirt >= 1), the dirt a bail leaves on the player and on NPC skaters in created looks: enabled
-- (true; false = always clean), rise per 1/60 s after an injury, 0.001..10000 (1), full, the amount that covers everything,
-- 1..10000 (100), fade per 1/60 s outside a bail, 0..10000 (0.01; 0 = it stays). doc 57, Mods.
--   sdk.world.set_tuning("dirt", {rise = 5, fade = 0})
-- "cutscenes" (sdk.capabilities.cutscenes >= 1), what a scene's camera channels are read with: slowest / fastest
-- 0.001..10 (0.01 / 1, the clock's rate), shake_view_degrees 1..179 (60), photo_flash / restart_flash = {brightness,
-- contrast, saturation}, each {to -16..16, rise, hold, fall 0..60 s}, sun_center {90, 0, 90} (degrees), sun_scale
-- {1/90, 1/180, 1/90}, shadow_levels (three, rising, 0.01..1000: {1, 4, 16}), fade_colors (five {r, g, b}, 0..1: black,
-- white, red, green, blue), fade_scale 0..1 (0.01). doc 43, Cutscene values for mods.
--   sdk.world.set_tuning("cutscenes", {fade_colors = {{0.1, 0, 0.2}, {1, 1, 1}, {1, 0, 0}, {0, 1, 0}, {0, 0, 1}}})
-- "area_grading" (sdk.capabilities.area_grading >= 1), the color, exposure, fog and bloom by area of a Skate 2 map (nothing
-- on a map without them): enabled (true),
-- strength 0..1 (1, the color cube's share of the picture), cube = one of the map's color cubes by name, in every area
-- (sdk.world.tuning(key, "area_grading") lists them as `cubes`), hold = "meter" (the exposure follows the picture within the
-- area's range) or "max" (it stays at the area's highest), and the seconds a new area takes, each 0..600:
-- cube_seconds (1.8), exposure_seconds (0), fog_seconds (5), bloom_threshold_seconds (0.25), bloom_seconds (2). What a mod
-- sets in "bloom" wins over the areas. doc 65, Color by area.
--   sdk.world.set_tuning("area_grading", {cube = "cc_70s", strength = 0.5})
-- The face of one NPC skater (`id` of its living_world events; at most 64 at once per mod) or of the player and every NPC
-- skater, as sdk.player.set_face.
function sdk.world.set_npc_face(id, poses) submit{kind="face_set",target="npc",id=id,poses=poses} end
function sdk.world.set_all_faces(poses) submit{kind="face_set",target="everyone",poses=poses} end
-- Reset one dynamic prop (stable map id) to its authored pose, at rest; its saved layout entry is
-- dropped (retail cMsgResetDMO; refused for the held prop). doc 27, Object Dropper and reset.
function sdk.world.reset_prop(id) submit{kind="world_reset_prop",id=id} end
-- Upright one prop (retail phone Upright, cMsgUprightDMO): 2 s self-righting window.
function sdk.world.upright_prop(id) submit{kind="world_upright_prop",id=id} end
-- Convenience (not a retail action): reset_prop for every moved or placed prop.
function sdk.world.reset_moved_props() submit{kind="world_reset_moved_props"} end
sdk.discord = { version = 1 }
-- The two lines of the player's Discord status (sdk.capabilities.discord_status >= 1), 2..128 characters each; a line
-- left out stays the game's own, and no lines at all give both back. Shown only while the player keeps Discord Status
-- on; given back when the mod stops.
function sdk.discord.set_status(details,state) submit{kind="discord_status",details=details,state=state} end
-- Hold (true) or release (false) this mod's pause of the world step (sdk.capabilities.world_pause >= 1): the
-- skater, props, the living world and every mod's on_fixed_update stand still while any mod holds one, as during
-- a film's PauseSimulation; on_update, the camera, HUD and sound keep running. Released when the mod stops.
function sdk.world.pause_simulation(on) submit{kind="world_pause_simulation",on=on ~= false} end
-- Start a timed screen look (sdk.capabilities.world_looks >= 1): "objective_complete" (1 s), "challenge_success" or
-- "challenge_failed" (3 s). The disc's curves change only the bloom gains, visible in the skate parks.
function sdk.world.play_look(look) submit{kind="world_play_look",look=look} end
-- Keep areas of the loaded map closed to peds (sdk.capabilities.ped_areas >= 1): at most 32 boxes {center = {x, y, z},
-- size = {w, h, d}, yaw? (radians)}. No new ped appears inside and the benches, bins and other props there are not used;
-- peds already there walk on. Each call replaces this mod's areas; nil or {} opens them, as do the mod's end and a map
-- change (call it again on world_changed). A challenge has its own: living_world in sdk.challenges.add.
function sdk.world.close_to_peds(areas) submit{kind="world_close_to_peds",areas=areas} end
-- The placed skate.PARK pieces (sdk.capabilities.park_pieces >= 1): change = {color = {r, g, b} (0..1 each), style = "downtown"
-- (the Object Dropper's style names, or the ending of the piece's own name)}, one or both. Ends with the mod. doc 31.
function sdk.world.set_park_piece(id, change) submit{kind="world_set_park_piece",id=id,color=change.color,style=change.style} end
function sdk.world.reset_park_piece(id) submit{kind="world_reset_park_piece",id=id} end
-- Asks for the loaded park's pieces: sdk.commands.result(key).value = {{id, template, position, color?, style?}, ...}; color
-- and style only once the Object Dropper opened or a mod changed a piece.
function sdk.world.park_pieces(key) sdk.engine.inspect(key, "park_pieces") end
-- The player's saved parks (sdk.capabilities.saved_parks >= 1): sdk.commands.result(key).value = {{id, name, layout, pieces,
-- objects, loaded}, ...}. save_park keeps the park the player stands in as a new one (a taken name is an error; a mod never
-- overwrites or deletes a park). load_park travels there; unsaved changes need opts.discard = true. Event: on_event
-- {name="park_saved", id, park_name, layout}, also for the player's own saves. doc 39.
function sdk.world.saved_parks(key) sdk.engine.inspect(key, "saved_parks") end
-- Asks for the traffic cars on the road (sdk.capabilities.traffic_cars >= 1): sdk.commands.result(key).value =
-- {{id, type, model, position, forward, velocity, bounds, gloss, drawn}, ...} (drawn = where it is on screen this frame). doc 26h.
function sdk.world.traffic_cars(key) sdk.engine.inspect(key, "traffic_cars") end
-- Asks for the other skaters around (sdk.capabilities.npc_skaters >= 1): sdk.commands.result(key).value =
-- {{id, character, position, forward}, ...}; id is the one of their living_world events. doc 26c.
function sdk.world.npc_skaters(key) sdk.engine.inspect(key, "npc_skaters") end
function sdk.world.save_park(name) submit{kind="world_save_park",name=name} end
function sdk.world.load_park(id, opts) submit{kind="world_load_park",id=id,discard=(opts or {}).discard} end
-- Create a dynamic prop mid-game: a copy of map prop `from` (stable map id: model, collision,
-- physics) at opts.position {x, y, z}, turned opts.yaw radians, thrown at opts.velocity {x, y, z}
-- m/s with opts.spin {x, y, z} rad/s (arrays). The same key again replaces it; the mod's props go on disable.
-- doc 27, Props created mid-game.
function sdk.world.spawn_prop(key, from, opts)
  opts = opts or {}
  submit{kind="world_spawn_prop",key=key,from=from,position=opts.position,yaw=opts.yaw,velocity=opts.velocity,spin=opts.spin}
end
-- Drop an Object Dropper catalog prop (its item name, e.g. "am_DMO_Glbl_safetyBarrierLong"; the list is
-- assets/private/object-dropper/object-dropper.json) at opts.position, turned opts.yaw; same keys and cleanup as
-- spawn_prop. doc 27, Object Dropper catalog export.
function sdk.world.drop_object(key, name, opts)
  opts = opts or {}
  submit{kind="world_spawn_prop",key=key,catalog=name,position=opts.position,yaw=opts.yaw,velocity=opts.velocity,spin=opts.spin}
end
function sdk.world.remove_prop(key) submit{kind="world_remove_prop",key=key} end
-- Open (true) or close (false) the Object Dropper, as the phone's LB + B does. doc 27, Object Dropper.
function sdk.world.object_dropper(open) submit{kind="world_object_dropper",open=open ~= false} end

-- This mod's own props in the Object Dropper's list (sdk.capabilities.dropper_props >= 1). add(id, options): the same id
-- again replaces the prop, placed ones included. The full name is "<mod id>:<id>" (sdk.world.drop_object takes it too); saved
-- parks use it, so keep ids the same between versions. A mistake is a Lua error that names the field; a bad file stops the mod.
--   name = "Wave"           shown in the list, 1..40 characters
--   model = "wave.glb"      meters, y up, the origin on the ground
--   collision = "wave_collision.glb"   the solid shape, at most 4096 triangles, outward facing; without it the model itself
--   scale = 0.25..4 (1)     sizes model, solid shape and grind_edges together
--   mass = 0.5..20000 kg    a loose prop; without it the prop is fixed and never moves (fixed = false: loose, 50 kg)
--   grind_edges = {{{x, y, z}, {x, y, z}, ...}, ...}   up to 32 lines of 2..32 points
--   surface = "concrete" (default), "asphalt", "wood", "metal" or an audio tag 0..127
--   like = "am_DMO_Glbl_..."   a catalog item whose hit sounds and surface (and weight, when loose) it takes
--   cost = 1..47 (1)        places in the object budget
--   category = a sub-category's key in object-dropper.json; without it "Custom props"
-- When the mod stops, its rows and placed props go; a park keeps where they stood. doc 59.
sdk.dropper = { version = 1 }
function sdk.dropper.add(id, options) submit{kind="dropper_add",id=id,options=options} end
function sdk.dropper.remove(id) submit{kind="dropper_remove",id=id} end

-- The game's strings (doc 52, Mods). get(id): the text shown for a string id (e.g. "ID_COMMON_OK") in the chosen
-- language with the running mods' text over it, nil when there is none. set(id, text): this mod's text for the id
-- (nil removes it), over its text/*.json files; it goes on disable. Screens built later pick it up.
-- language(): "english", "french", "german", "italian", "spanish" or "dutch".
sdk.text = { version = 1 }
function sdk.text.get(id) if text_get_host then return text_get_host(id) end end
function sdk.text.set(id, text) submit{kind="text_set",id=id,text=text} end
function sdk.text.language() if text_language_host then return text_language_host() end return "english" end

-- Instant replay (doc 37). Every drawn actor is recorded, mod props and anything a mod tags included.
-- Read the state from snapshot.replay_state {active, cursor, start, end, frames, bytes, max_frames,
-- byte_budget, markers = {{time, label, owner}}}.
sdk.replay = { version = 1 }
-- Open the replay at the newest frame (refused in multiplayer and when nothing is recorded yet).
function sdk.replay.open() submit{kind="replay_open"} end
-- A marker at the newest recorded frame (retail keeps up to 50, provider id 10); the mod's markers go on disable.
function sdk.replay.marker(label) submit{kind="replay_marker",label=label} end
-- Override the recording limits (retail 5400 frames; byte budget ours): opts.max_frames, opts.byte_budget, and
-- opts.share_max_seconds (the longest edit that can be shared or saved, retail 60 s), opts.max_markers (mod markers
-- held at once, retail 50) and opts.max_camera_keys (camera keys on the editor's timeline, retail 100; reaches an
-- editor opened afterward). Both caps take 1..1000.
-- nil restores the defaults; the mod's override goes on disable. Last writer wins.
function sdk.replay.set_limits(opts)
  opts = opts or {}
  submit{kind="replay_set_limits",max_frames=opts.max_frames,byte_budget=opts.byte_budget,share_max_seconds=opts.share_max_seconds,
    max_markers=opts.max_markers,max_camera_keys=opts.max_camera_keys}
end
-- The replay cameras' world collision and leash (retail: collide on, radius 0.1 m, leash 40 m): opts.collide
-- (false = cameras pass through walls), opts.radius, opts.leash; opts.follow_eye = 'camera' (retail: a Follow key's
-- eye rides the recorded gameplay camera, upright), 'camera_full' (with its pitch and roll) or 'skater';
-- opts.fill_section = false keeps the recorded camera before the first key and makes every camera pick a plain insert
-- (retail true: a camera picked on a clip with no keys covers the whole clip, and another camera picked inside a keyed
-- section asks "Change Camera" and replaces that section); opts.playback_collide (default true: retail's camera never
-- clips) keeps keyed cameras out of the world during editor playback; false lets them pass through. nil restores the default; the
-- override goes on disable.
function sdk.replay.set_camera(opts)
  opts = opts or {}
  submit{kind="replay_set_camera",collide=opts.collide,radius=opts.radius,leash=opts.leash,follow_eye=opts.follow_eye,fill_section=opts.fill_section,playback_collide=opts.playback_collide}
end

-- World audio extension 1 (backward-compatible with API 2): publish traffic vehicles, peds and
-- skaters to the game's retail world audio (the same path engine systems use). Keys are scoped
-- to the calling mod; 48 objects per mod, 128 in all; an object not updated for 0.5 s is parked;
-- everything is removed when the mod is disabled or reloaded. The retail limits decide which
-- objects sound (4 nearest cars within 40 m, 15 nearest peds within 50 m, 1 skater within 30 m).
-- Version 4: a mod's cars and peds take their own MixMap instance by default (16 + 16, the nearest
-- own ones play, the rest wait); `slots = 'shared'` puts one in retail's pools instead.
sdk.world_audio = { version = 4 }
function sdk.world_audio.spawn(key, kind, opts)
    submit{kind="world_audio_spawn",key=key,object=kind,options=opts or {}}
end
function sdk.world_audio.update(key, opts)
    submit{kind="world_audio_update",key=key,options=opts or {}}
end
-- event: 'horn' {kind=1..5, seconds=s}, 'alarm' (retail's 8 s), 'speech' {value=name or number, to=voice id of the person the line is for},
-- 'impact' {speed=m/s, source='player'|'character'|'vehicle'|'object'}: something touched this car; a parked
-- car (option parked=true, or not updated for 0.5 s) sets its alarm off as retail does (contact > 0.1, 8 s,
-- every further contact restarts it)
function sdk.world_audio.event(key, event, opts)
    submit{kind="world_audio_event",key=key,event=event,options=opts or {}}
end
function sdk.world_audio.remove(key) submit{kind="world_audio_remove",key=key} end
-- The announcer channel (retail's contest commentator, models 35 / 36). Free skate has no announcer
-- (retail: a pro's crash near the camera asks for 480_slam_pro and finds no line); naming one makes
-- those requests speak. announcer(nil) clears it (also when the mod stops).
function sdk.world_audio.announcer(character)
    submit{kind="world_audio_announcer",character=character}
end
-- event: an announcer event id (24576..24751) or name ('480_slam_pro', '422_slam', '480');
-- opts: {pro=model (its announcer pro id fills word 2), words={...} (the request block from word 0)}.
function sdk.world_audio.announce(event, opts)
    submit{kind="world_audio_announce",event=event,options=opts or {}}
end
-- Retail's car alarm trigger: opts {enabled=bool, min_impact=m/s, seconds=s} replace the rule's numbers for
-- every car (engine traffic too); alarm_rule() goes back to retail's. Cleared when the mod stops.
function sdk.world_audio.alarm_rule(opts)
    submit{kind="world_audio_alarm_rule",options=opts}
end
-- {kind=..., audible=bool, instance=n or nil, parked=bool, alarm=seconds left or nil} for one of this
-- mod's objects (nil if unknown).
function sdk.world_audio.read(key)
    local owners = as_table(sdk.snapshot.world_audio) or {}
    return (owners[sdk.mod_id] or {})[key]
end
-- {more_audible=bool, instances={traffic=4, peds=15, skaters=1}, published={...}}
function sdk.world_audio.info()
    return as_table(sdk.snapshot.world_audio_info) or {more_audible=false,instances={traffic=4,peds=15,skaters=1}}
end

sdk.player = {}
function sdk.player.suspend(suspended) submit{kind="player_suspend",suspended=suspended} end
-- Faces (sdk.capabilities.faces >= 1): replace the expression the animations give a skater. poses = {{index, weight}, ...}:
-- at most 16, index 0..127 (retail's characters have poses 0..29, 0 = at rest), weight 0..1, blended by their share. nil gives
-- the face back. The newest call that covers a skater wins; everything ends with the mod. Cutscenes keep their own faces.
function sdk.player.set_face(poses) submit{kind="face_set",target="player",poses=poses} end
function sdk.player.physics() return as_table(sdk.snapshot.player_physics) or {} end
function sdk.player.contacts() return sdk.player.physics().contacts or {} end
function sdk.player.joints() return sdk.player.physics().joints or {} end
function sdk.player.parts() return sdk.player.physics().parts or {} end
function sdk.player.set_joint(joint, options) submit{kind="player_joint",joint=joint,options=options} end
function sdk.player.reset_joint(joint) submit{kind="player_reset_joint",joint=joint} end
function sdk.player.reset_joints() submit{kind="player_reset_joints"} end
function sdk.player.teleport(options) submit{kind="player_teleport",options=options} end
function sdk.player.read() return as_table(sdk.snapshot.player) or {} end
function sdk.player.skaters() return as_table(sdk.snapshot.skaters) or {} end
function sdk.player.skater(id)
    local all = sdk.player.skaters()
    return all[tostring(id)]
end
function sdk.player.attach(body, offset) submit{kind="player_attach",body=body,offset=offset or {0,0,0}} end
function sdk.player.detach(options) submit{kind="player_detach",options=options or {}} end
function sdk.player.detach_error() return sdk.snapshot.detach_error end
function sdk.player.detaching() return sdk.snapshot.detach_pending == true end
function sdk.player.attached()
    local a = as_table(sdk.snapshot.attach)
    return a and a.body or nil
end

-- The local player's skateboard (sdk.capabilities.board >= 1). sdk.board.set(options) replaces what this mod set before;
-- everything is optional and a field left out keeps the player's own board. Nothing is saved to the player's skater, other
-- players in a session see the player's own board, and the board comes back when the mod stops or reloads. With several
-- mods the first to set a field keeps it. A mistake is a Lua error that names the field; a missing file stops the mod.
--   deck / trucks / wheels = {
--     model = "deck.glb"     a mesh in place of the part's: meters, y up, the nose toward +z, the origin on the ground under
--                            the middle of the board. No rig: a node named TRUCK_FRONT, TRUCK_BACK, LEFT_WHEELFRONT,
--                            RIGHT_WHEELFRONT, LEFT_WHEELBACK or RIGHT_WHEELBACK (or inside one) moves with that part of
--                            the board, all else with the deck. Wheels need the four wheel nodes.
--     picture, normal        PNGs in the part's own texture layout (normal: OpenGL style, green up)
--     tint = {r, g, b}       0..1 each, multiplied with the picture
--     metal, roughness       0..1; either one switches the part from the game's board shading to the engine's
--   }
--   deck.grip / graphic / edge = {picture = "logo.png"}: a picture over the top, the bottom or the sides only; see-through
--   pixels show the deck below. About 4:1 for grip (nose right) and graphic (nose left); edge runs from tail (top) to nose.
--   With columns, rows (1..64), frames (default columns * rows) and fps (above 0..120, default 12) the picture is a sprite
--   sheet, played left to right, then down.
--   tint = {r, g, b} colors the picture. cut = "web.png" cuts it like griptape: white is cut away, and gap = {r, g, b} and /
--   or gap_picture = "wood.png" show there (without them the deck). Not for moving pictures.
--   truck_tightness, wheel_hardness = 0..1 as the player's sliders, clamped
-- PNGs: at most 4096 x 4096 and 16 MiB. The board goes back to the player's while a board or outfit is being edited.
-- doc 58.
--   sdk.board.set({deck = {graphic = {picture = "logo.png", columns = 4, rows = 4, fps = 15}}, truck_tightness = 0.3})
sdk.board = { version = 1 }
function sdk.board.set(options) submit{kind="board_set",options=options} end
function sdk.board.reset() submit{kind="board_set"} end
-- Asks for the board as shown now, all mods together: sdk.commands.result(key).value = {look, shown = {deck, trucks, wheels},
-- truck_tightness, wheel_hardness}; shown = false while that part's files load or while it is the player's own.
function sdk.board.read(key) sdk.engine.inspect(key, "board") end

sdk.camera = { version = 2 }
-- Persistent, render-rate camera. Does not write the body's pose or velocity.
function sdk.camera.rig(body, options)
    submit{kind="camera_rig",body=body,options=options or {}}
end
function sdk.camera.clear() sdk.camera.clear_follow() end
function sdk.camera.follow(body, offset) submit{kind="camera_follow",body=body,offset=offset or {0,2.5,-6}} end
function sdk.camera.clear_follow() submit{kind="camera_follow",body=nil,offset={0,2.5,-6}} end
-- Follow a traffic car (id from sdk.world.traffic_cars) as smoothly as it is drawn (sdk.capabilities.camera >= 5).
-- offset = {left, up, forward} from the car, turning with it; nil id releases the camera. It is released when the car is gone.
function sdk.camera.follow_car(id, offset) submit{kind="camera_follow_car",car=id ~= nil and tostring(id) or nil,offset=offset or {0,2.5,-6}} end
function sdk.camera.set(position, look_at) submit{kind="camera_set",position=position,look_at=look_at} end
-- Lock the gameplay camera onto a multiplayer skater. nil restores the native camera.
function sdk.camera.watch(peer) submit{kind="camera_watch",peer=peer ~= nil and tostring(peer) or nil} end
function sdk.camera.capture(key, options) submit{kind="camera_capture",key=key,options=options} end
function sdk.camera.clear_capture(key) submit{kind="camera_clear_capture",key=key} end
-- Retail Camera Angle (Game Settings > Control Settings): "low" or "high" (capability camera >= 4).
-- read() = {selected = player's setting, active = what the camera graph uses, owner = mod forcing it or nil,
--           shot = current stock shot, tuned = {shot = owner}}.
function sdk.camera.angle() return as_table(sdk.snapshot.camera_angle) or {} end
-- Force "low" / "high"; nil returns to the player's setting. One mod at a time; released on disable.
function sdk.camera.set_angle(angle) submit{kind="camera_angle",angle=angle} end
-- Replace stock values of one camera shot by retail attribute name (PositionDistance, PositionElevation,
-- FramingPitch, ...); nil restores the stock shot. One mod per shot; released on disable.
function sdk.camera.tune_shot(shot, patch) submit{kind="camera_shot_tune",shot=shot,patch=patch} end

sdk.session = {}
function sdk.session.info() return as_table(sdk.snapshot.session) or {} end
function sdk.session.claim() submit{kind="session_claim"} end
function sdk.session.transfer(peer) submit{kind="session_transfer",peer=tostring(peer)} end
function sdk.session.teleport(peer, options) submit{kind="session_teleport",peer=tostring(peer),options=options} end

sdk.volumes = {}
function sdk.volumes.box(key, options) submit{kind="volume_box",key=key,options=options} end
function sdk.volumes.remove(key) submit{kind="volume_remove",key=key} end
function sdk.volumes.read(key)
    local owners = as_table(sdk.snapshot.volumes) or {}
    return (owners[sdk.mod_id] or {})[key]
end

-- HUD minimap icons (fe_map_icons record names, default "race_gate" as retail's script icons; doc 31 "HUD minimap").
sdk.minimap = { version = 1 }
function sdk.minimap.icon(key, options) submit{kind="minimap_icon",key=key,options=options} end
function sdk.minimap.remove(key) submit{kind="minimap_remove",key=key} end
function sdk.minimap.show(shown) submit{kind="minimap_show",shown=shown and true or false} end

-- Named trigger volumes (retail map volumes, custom-map volumes, mod volumes).
-- Events arrive in on_event: {name="trigger_entered"|"trigger_exited", body=..., volume=...}.
sdk.triggers = { version = 1 }
local function trigger_snapshot() return as_table(sdk.snapshot.triggers) or {} end
function sdk.triggers.list() return as_table(trigger_snapshot().volumes) or {} end
function sdk.triggers.get(id)
    for _, v in ipairs(sdk.triggers.list()) do
        if v.id == id or v.name == id then return v end
    end
end
function sdk.triggers.inside(body)
    return (as_table(trigger_snapshot().bodies) or {})[body or "player"] or {}
end
function sdk.triggers.box(key, options) submit{kind="trigger_box",key=key,options=options} end
function sdk.triggers.remove(key) submit{kind="trigger_remove",key=key} end
-- A teleporter (doc 38 "Teleporters"): {volume=<volume id or own box key>, exits={{position={x,y,z}, heading=<rad>,
-- map=<map name>?, world=<world row>?}, ...}, title=<prompt text>?, indicator=<ribbon_indicator key>?,
-- indicator_position={x,y,z}?, indicator_style=<visualindicators row>?, indicator_colour=<ribbon_spline_colour row>?}; nil options remove it. Events: {name="teleporter_used",
-- teleporter=<id>, exit=<1-based index>, body="player"}.
function sdk.triggers.set_enabled(id, enabled) submit{kind="trigger_enable",id=id,enabled=enabled ~= false} end
local function non_empty(t) if type(t) == "table" and next(t) ~= nil then return t end return nil end
function sdk.triggers.teleporter(key, options) submit{kind="trigger_teleporter",key=key,options=non_empty(options)} end
function sdk.triggers.track(key, options) submit{kind="trigger_track",key=key,options=non_empty(options)} end
function sdk.triggers.untrack(key) submit{kind="trigger_untrack",key=key} end
function sdk.triggers.configure(options) submit{kind="trigger_configure",options=non_empty(options)} end

-- Music (docs/hails-additions/11-audio.md "Music banks"): the music queue, the player's own banks through playlists
-- (made with `skate3rust --pack-music-folder` and `--music-playlist`), the disc soundtrack, volume, the playing
-- PathFinder graph's variables and events, the custom-track caption. on_event gets
-- {name="music_track_started", title, artist, custom}. A mod's queue, volume and caption end with the mod.
-- Do not share banks that hold copyrighted music: share playlists for people's own banks.
sdk.music = { version = 1 }
local function music_snapshot() return as_table(sdk.snapshot.music) or {} end
function sdk.music.state() return music_snapshot() end
function sdk.music.playing() return as_table(music_snapshot().playing) end
-- opts: {soundtrack=true} adds every disc soundtrack track, {shuffle=true|false} overrides the playlist's shuffle.
function sdk.music.play_playlist(path, opts) opts = opts or {}; submit{kind="music_playlist",path=path,queue=false,soundtrack=opts.soundtrack == true,shuffle=opts.shuffle} end
function sdk.music.queue_playlist(path, opts) opts = opts or {}; submit{kind="music_playlist",path=path,queue=true,soundtrack=opts.soundtrack == true,shuffle=opts.shuffle} end
function sdk.music.play_soundtrack(track) submit{kind="music_soundtrack",track=track} end
function sdk.music.stop() submit{kind="music_stop"} end
function sdk.music.skip() submit{kind="music_skip"} end
function sdk.music.set_volume(level) submit{kind="music_volume",level=level} end
function sdk.music.set_var(name, value) submit{kind="music_var",name=name,value=value} end
function sdk.music.post(event) submit{kind="music_post",event=event} end
function sdk.music.caption(options) submit{kind="music_caption",options=non_empty(options)} end
-- Spotify passthrough (the local app takes over the music and the caption): true / false while the mod runs, nil back
-- to the engine's setting. sdk.music.state().external = {title, artist} while Spotify plays.
function sdk.music.spotify(on) submit{kind="music_external",on=on} end

-- Challenges (own the spot): the current map's challenges with their saved records, the run going, start / abort,
-- hiding a challenge's sign-up, and per-mod value overrides (undone when the mod stops). Events arrive in on_event:
-- {name="challenge_discovered"|"challenge_started"|"challenge_ended"|"challenge_personal_best", challenge=id, ...}.
-- docs/hails-additions/42-challenges.md "Mod entry".
sdk.challenges = { version = 1 }
local function challenge_snapshot() return as_table(sdk.snapshot.challenges) or {} end
-- false while the player has the Challenges opt-in off (nothing runs then; start fails).
function sdk.challenges.on() return challenge_snapshot().on == true end
function sdk.challenges.list() return as_table(challenge_snapshot().list) or {} end
function sdk.challenges.get(id)
    for _, c in ipairs(sdk.challenges.list()) do
        if c.id == id then return c end
    end
end
function sdk.challenges.run() return as_table(challenge_snapshot().run) end
function sdk.challenges.start(id) submit{kind="challenge_start",id=id} end
-- Presentation groups (sdk.capabilities.presentation >= 1; ours, retail's event types): play a list of events,
-- each {type, arg1?, arg2?} as the disc's rows, e.g. {{"FadeOut", "0.5"}, {"Wait", "1"}, {"NIS", "tut_sksc_01"},
-- {"FadeIn", "0.5"}} (also Speech, SFX, TeleportLocalPlayer, CentralMessage, SetSimRate, ShowTutorialCalloutHUD ...).
-- One group plays at a time; a new one waits behind it (up to 8). The group is "mod:<your id>/<key>"; it is
-- stopped when the mod stops. sdk.presentation.state(key) asks for {playing, queued, fade_amount} (sdk.commands.result(key));
-- on_event {name="presentation_fade", amount} comes each frame while a fade posts its amount (0 clear, 1 covered).
sdk.presentation = { version = 1 }
function sdk.presentation.play(key, events) submit{kind="presentation_play",key=key,events=events} end
function sdk.presentation.stop(key) submit{kind="presentation_stop",key=key} end
function sdk.presentation.state(key) sdk.engine.inspect(key, "presentation") end
function sdk.challenges.abort() submit{kind="challenge_abort"} end
function sdk.challenges.place_photographer() submit{kind="challenge_place_photographer"} end
-- A challenge course (a missions.big hull, e.g. "street_univ_01") over the district: render, collision and rails.
-- It stays until unload_course or the mod stops; on_event {name="course", hull, state="ready"|"failed"|"unloaded"}.
function sdk.challenges.load_course(hull) submit{kind="challenge_course",hull=hull,loaded=true} end
function sdk.challenges.unload_course(hull) submit{kind="challenge_course",hull=hull,loaded=false} end
function sdk.challenges.set_enabled(id, enabled) submit{kind="challenge_enable",id=id,enabled=enabled ~= false} end
function sdk.challenges.configure(id, options) submit{kind="challenge_configure",id=id,options=non_empty(options)} end
-- A whole new own the spot challenge (sdk.capabilities.challenge_add >= 1; ours): definition = {title, map? (the
-- loaded map), boundary = {center = {x, y, z}, size = {w, h, d}, yaw? (radians)}, spot = box (where lines score),
-- scoring? = box (default the spot), start = {position = {x, y, z}, yaw?}, sign_up? = place (default the start),
-- sign_up_radius? (10), discovery_radius? (100), owned_points? (1000), killed_points? (1500), out_of_bounds_time? (5 s),
-- owned_display_time?, killed_display_time?, manuals_connect? (true: a manual joins tricks into one line),
-- connector_volumes? = {box, ...} (at most 32: where it does with manuals_connect = false), living_world? (challenge_add
-- >= 2) = {{operation = "clear_all"}, {operation = "clear", area = box}, {operation = "close", area = box}, ...} (at most 32,
-- in order at the start: every ped and car goes, those in the box go, those in the box go and it stays closed to peds until
-- the challenge ends)}. Its id in sdk.challenges.list() / start() is "mod:<your id>/<id>";
-- it is discovered, signed up for, run, scored and saved like a disc challenge, and goes when the mod stops.
function sdk.challenges.add(id, definition) submit{kind="challenge_add",id=id,definition=definition} end
function sdk.challenges.remove(id) submit{kind="challenge_remove",id=id} end
-- The pros standing at the challenge spots in free skate (sdk.capabilities.challenge_hosts >= 1). A host is known by its
-- challenge id and element (0, 1, ...). host = {entity (a livingworld_entities record), map? (the loaded map),
-- position = {x, y, z}, yaw? (radians), flag? (while its own challenge runs: 0 leaves, 1 stays (default), 2 moves to
-- challenge_spot), challenge_spot? = {position = {x, y, z}, yaw?}}. It stands while that challenge is available and the
-- player is near. Every change ends with the mod.
function sdk.challenges.set_host(challenge, element, host)
    local c = {}
    for k, v in pairs(host) do c[k] = v end
    c.kind, c.challenge, c.element = "challenge_host_set", challenge, element or 0
    submit(c)
end
function sdk.challenges.remove_host(challenge, element) submit{kind="challenge_host_remove",challenge=challenge,element=element or 0} end
-- Undo this mod's own set_host / remove_host.
function sdk.challenges.reset_host(challenge, element) submit{kind="challenge_host_reset",challenge=challenge,element=element or 0} end
-- Asks for the loaded map's hosts: sdk.commands.result(key).value = {{challenge, element, entity, map, position, yaw, flag,
-- challenge_spot?, standing}, ...}.
function sdk.challenges.hosts(key) sdk.engine.inspect(key, "challenge_hosts") end

-- Career (with the Challenges opt-in): board sales, money, milestones, armed actions, flags, team and achievements.
-- Changes stay with the career when the mod stops; flags a mod sets go under "<mod id>:<name>" unless the career
-- already has that flag. Events in on_event: {name="career_paid"|"career_action_fired"|"career_milestone"|
-- "career_teammate"|"career_tier"|"career_achievement"|"career_team_name"|"career_teammate_name"|"career_teammate_look"|"career_teammate_creator"|
-- "career_teammate_choice", ...}.
-- docs/hails-additions/43-career.md.
sdk.career = { version = 1 }
local function career_snapshot() return as_table(sdk.snapshot.career) or {} end
function sdk.career.on() return career_snapshot().on == true end
function sdk.career.get() return career_snapshot() end
-- The new teammate's card while it is up, else nil: {n, name (typed on it, "" before), choice (the picked row's text id),
-- naming (the keyboard is up), away (the creator or preset list is up), rows = {{id, enabled}, ...}}. A pick sends
-- {name="career_teammate_choice", n, row (0, 1, 2), choice}.
function sdk.career.teammate_card() return as_table(career_snapshot().teammate_card) end
function sdk.career.add_sales(amount, reason) submit{kind="career_add_sales",amount=amount,reason=reason} end
function sdk.career.add_money(amount) submit{kind="career_add_money",amount=amount} end
function sdk.career.arm_action(id) submit{kind="career_arm_action",id=id} end
function sdk.career.set_flag(name, value) submit{kind="career_set_flag",name=name,value=value ~= false} end
function sdk.career.grant_achievement(name) submit{kind="career_grant_achievement",name=name} end
function sdk.career.grant_unlock(category, name) submit{kind="career_grant_unlock",category=category,name=name} end
function sdk.career.grant_reward(id, big) submit{kind="career_grant_reward",id=id,big=big == true} end
function sdk.career.skip_start() submit{kind="career_skip_start"} end
function sdk.career.activate_challenge(id) submit{kind="career_activate_challenge",id=id} end
function sdk.career.activate_group(id) submit{kind="career_activate_group",id=id} end
function sdk.career.set_team_name(name) submit{kind="career_team_name",name=name} end
function sdk.career.set_teammate_name(n, name) submit{kind="career_teammate_name",n=n,name=name} end
function sdk.career.set_teammate_preset(n, id) submit{kind="career_teammate_preset",n=n,id=id} end
function sdk.career.set_teammate_look(n, profile) submit{kind="career_teammate_look",n=n,profile=profile} end
-- Career stats and Personal Bests, read only: rows by retail row number (from 0) or name.
local function stat_value(values, names, row)
    local s = as_table(sdk.snapshot.career_stats) or {}
    if type(row) == 'number' then return (s[values] or {})[row + 1] end
    for i, name in ipairs(s[names] or {}) do if name == row then return s[values][i] end end
    return nil
end
local function stat_rows(values, names)
    local rows = {}
    for i, name in ipairs(names or {}) do rows[i] = {row=i - 1, name=name, value=values[i]} end
    return rows
end
function sdk.career.stat(row) return stat_value('totals', 'total_names', row) end
function sdk.career.best(row) return stat_value('bests', 'best_names', row) end
function sdk.career.stats()
    local s = as_table(sdk.snapshot.career_stats) or {}
    return {totals=stat_rows(s.totals, s.total_names), bests=stat_rows(s.bests, s.best_names), moved=s.moved or {}}
end
-- Who rides beside the player in a team challenge when the player picked nobody; dropped when the mod stops.
function sdk.career.set_team_picks(challenge_id, characters) submit{kind="career_team_picks",id=challenge_id,characters=characters} end
function sdk.career.clear_team_picks(challenge_id) submit{kind="career_team_picks",id=challenge_id} end
-- The Challenge Map's option rules {sign_up_only, sign_up_labels, replay_tab, never_ask}; nil restores.
function sdk.career.set_map_rules(rules)
    local copy
    if rules ~= nil then
        copy = {}
        for k, v in pairs(rules) do copy[k] = v end
        if type(copy.sign_up_labels) == 'table' then
            local labels = {}
            for t, label in pairs(copy.sign_up_labels) do
                labels[type(t) == 'number' and string.format('%d', t) or t] = label
            end
            copy.sign_up_labels = labels
        end
    end
    submit{kind="career_map_rules",options=copy}
end

sdk.input = {}
-- Mapped gameplay action IDs by stable key (retail input.cfg GP_* order, see
-- sdk/GENERAL_API.md). Accepted wherever an action ID is.
sdk.input.action_ids = {
    left_stick_x=64, left_stick_y=65, left_stick_click=66,
    right_stick_x=67, right_stick_y=68, right_stick_click=69,
    left_trigger=70, right_trigger=71, left_bumper=72, right_bumper=73,
    dpad_up=74, dpad_down=75, dpad_left=76, dpad_right=77,
    x=78, y=79, a=80, b=81,
}
local function action_id(id)
    if type(id)=='string' then
        local mapped = sdk.input.action_ids[id]
        assert(mapped~=nil,'unknown action key '..id)
        return mapped
    end
    assert(type(id)=='number' and id%1==0 and id>=64 and id<=81,'action ID must be 64..81')
    return id
end
function sdk.input.down(key)
    local keys = sdk.snapshot.keys
    return keys ~= nil and keys[key] == true
end
-- Identity of the controller in slot 0..3 (default: the slot gameplay reads),
-- or nil when the slot is empty. Read-only.
function sdk.input.controller(slot)
    local c = as_table(sdk.snapshot.controllers) or {}
    if slot == nil then slot = c.active end
    if slot == nil then return nil end
    assert(type(slot)=='number' and slot%1==0 and slot>=0 and slot<=3,'controller slot must be 0..3')
    return (as_table(c.slots) or {})[slot+1]
end
function sdk.input.controllers()
    local c = as_table(sdk.snapshot.controllers) or {}
    local slots = as_table(c.slots) or {}
    return {active=c.active, slots={slots[1],slots[2],slots[3],slots[4]}}
end
function sdk.input.action(id)
    id = action_id(id)
    local actions = sdk.snapshot.actions
    return actions and actions[id-63] or 0.0
end
function sdk.input.pad()
    return as_table(sdk.snapshot.pad) or {buttons=0,triggers={0,0},left={0,0},right={0,0}}
end

sdk.assets = {}
function sdk.assets.objects(path)
    return assets_objects(path)
end

sdk.net = {}
function sdk.net.info()
  return as_table(sdk.snapshot.network) or {active=false,local_id="0",is_host=true,host_id="0",players={"0"},states={},status=""}
end
function sdk.net.publish(key,value) submit{kind="network_state",key=key,value=value} end
function sdk.net.read(peer,key)
  local n = as_table(sdk.snapshot.network) or {}
  return ((((n.states or {})[sdk.mod_id] or {})[tostring(peer)]) or {})[key]
end
function sdk.net.players()
  local n = sdk.net.info()
  return n.players or {n.local_id or "0"}
end

sdk.time = { elapsed = 0 }
local timers = {}
function sdk.time.after(key, seconds, callback)
    assert(type(key)=='string' and #key>0 and #key<=64,'invalid timer key')
    assert(type(seconds)=='number' and seconds>=0 and seconds<=86400,'invalid timer delay')
    assert(type(callback)=='function','timer callback must be a function')
    local count=0; for _ in pairs(timers) do count=count+1 end
    assert(timers[key] or count<64,'64 timers maximum')
    timers[key]={at=sdk.time.elapsed+seconds,callback=callback}
end
function sdk.time.cancel(key) timers[key]=nil end
function sdk._timers_due(dt)
    local at=sdk.time.elapsed+dt
    for _,timer in pairs(timers) do if timer.at<=at then return true end end
    return false
end
function sdk._advance(dt)
    sdk.time.elapsed=sdk.time.elapsed+dt
    if next(timers)==nil then return end
    local due={}
    for key,timer in pairs(timers) do if timer.at<=sdk.time.elapsed then due[#due+1]=key end end
    table.sort(due)
    for _,key in ipairs(due) do
        local timer=timers[key]
        if timer and timer.at<=sdk.time.elapsed then timers[key]=nil; timer.callback() end
    end
end

-- Unified low-level surface. All native IDs below are zero-based; Lua lists are not.
sdk.commands = {}
local command_serial, command_pending = 0, {}
function sdk.commands.request(key, command)
    command_serial=command_serial+1;command_pending[key]=command_serial
    submit{kind="request",key=key,token=command_serial,command=command}
    return command_serial
end
-- The answer to the latest request with this key; nil until it is there. In a loop, read it before asking again.
function sdk.commands.result(key)
    local result=((sdk.snapshot.command_results or {})[sdk.mod_id] or {})[key]
    if result and result.token==command_pending[key] then return result end
end
sdk.engine = {version=1}
function sdk.engine.systems() return (sdk.snapshot.engine or {}).systems or {} end
function sdk.engine.inspect(key,system) sdk.commands.request(key,{kind="engine_inspect",system=system}) end
function sdk.engine.read(system)
    local s=sdk.snapshot
    if system=="input" then return {pad=s.pad,actions=s.actions,keys=s.keys,controllers=s.controllers} end
    if system=="commands" then return (s.command_results or {})[sdk.mod_id] end
    local key=({player="player",rig="player_physics",bodies="physics",world="map",camera="camera",network="network",scoring="player"})[system]
    if key then return s[key] end
    return (s.engine or {})[system]
end
sdk.rig = {}
function sdk.rig.read(fields)
  if fields and sdk._rig_snapshot then return sdk._rig_snapshot(fields) end
  return sdk.player.physics()
end
function sdk.rig.parts() return sdk.rig.read({"parts"}).parts or {} end
function sdk.rig.joints() return sdk.rig.read({"joints"}).joints or {} end
function sdk.rig.contacts() return sdk.rig.read({"contacts"}).contacts or {} end
function sdk.rig.configure_joint(index,options) sdk.player.set_joint(index,options) end
function sdk.rig.reset_joint(index) sdk.player.reset_joint(index) end
function sdk.rig.reset() sdk.player.reset_joints() end
sdk.bodies = {}
function sdk.bodies.read(ref)
    if ref.kind=="mod" then return sdk.physics.read(ref.key) end
    local rig=sdk.rig.read();local list=ref.kind=="skater" and rig.parts or ref.kind=="board" and rig.board
    for _,b in ipairs(list or {}) do if b.index==ref.index then return b end end
end
function sdk.bodies.impulse(ref,value,point)
    if ref.kind=="mod" then sdk.physics.impulse(ref.key,value,point)
    else submit{kind="native_impulse",body={kind=ref.kind,index=ref.index},impulse=value,point=point,angular=false} end
end
function sdk.bodies.angular_impulse(ref,value)
    if ref.kind=="mod" then sdk.physics.torque_impulse(ref.key,value)
    else submit{kind="native_impulse",body={kind=ref.kind,index=ref.index},impulse=value,angular=true} end
end
-- Controller rumble (capability input_rumble): retail's rumble channels. low / high = motor levels 0..1, rate =
-- decay per second (0 = holds until stopped), channel = 0..1023 (this mod's own), pad = slot 0..3 (default: the
-- active pad). Nothing while Game Settings > Vibration is off. Stops when the mod stops.
function sdk.input.rumble(o)
    o=o or {}
    submit{kind="input_rumble",pad=o.pad,channel=o.channel or 0,low=o.low or 0,high=o.high or 0,rate=o.rate or 0}
end
function sdk.input.stop_rumble(pad) submit{kind="input_stop_rumble",pad=pad} end
-- Gameplay rumble sources (capability input_rumble): change retail's `rumble` row of a source by name (skeleton,
-- deck_impact, landing, powerslide, speed_wobble, push, wheel, truck, deck, foot_brake, deck_brake, foot_steps,
-- pumping, carving, offboard_landing). Fields: enabled, input_min, input_max, scale, surface, low_curve, high_curve,
-- second_vector, decay / high / low = {x={8 numbers}, y={8 numbers}}; a missing field keeps the row's value, nil o =
-- back to the row. One mod per source; undone when the mod stops.
function sdk.input.rumble_source(name,o) submit{kind="input_rumble_source",source=name,options=o} end
function sdk.input.override_action(id,value)
    if type(id)=='string' then id=action_id(id) end
    submit{kind="input_override",action=id,value=value}
end

sdk.graphs = {}
function sdk.graphs.read(graph) return (sdk.engine.read("graphs") or {})[graph] end
function sdk.graphs.set_enabled(graph,target,index,enabled) submit{kind="graph_gate",graph=graph,target=target,index=index,enabled=enabled} end

function sdk.rig.configure_part(index,options) submit{kind="rig_part",index=index,options=options} end
function sdk.rig.reset_part(index) sdk.rig.configure_part(index,nil) end

-- Retail menus (capability retail_menus = 1): the pause menu and Game Settings structure.
-- Entries: kind 'category' | 'item' | 'setting', keyed by retail internal names; new ones
-- are named '<mod id>.<name>'. Challenge Map nodes use their vault class as the kind and their vault key as
-- the id: 'map_listing' (tabs, folders), 'map_filter', 'map_category', 'fe_locations' (teleport locations,
-- e.g. sdk.menus.handle('fe_locations', 'dist_downtown_aletown', {...})), 'world', 'challenges',
-- 'map_commands', 'code_unlocks'; a node without a handler is greyed. Events arrive in on_event (name menu_select / menu_highlight /
-- menu_value). Everything is removed when the mod stops.
sdk.menus = { version = 1 }
local function menu_info() return as_table(sdk.snapshot.menus) or {} end
function sdk.menus.category(id, options) submit{kind="menu_category",id=id,options=options} end
function sdk.menus.item(id, options) submit{kind="menu_item",id=id,options=options} end
function sdk.menus.setting(id, options) submit{kind="menu_setting",id=id,options=options} end
function sdk.menus.hide(entry, id, modes) submit{kind="menu_hide",entry=entry,id=id,modes=modes} end
function sdk.menus.handle(entry, id, options) submit{kind="menu_handle",entry=entry,id=id,options=options} end
function sdk.menus.unhandle(entry, id) submit{kind="menu_unhandle",entry=entry,id=id} end
-- set_value: the mod's own top layer takes it as a menu change; on any other row (engine settings,
-- other mods) it is held in this mod's own layer on top, applied but never saved, removed on stop.
function sdk.menus.set_value(id, value) submit{kind="menu_set_value",id=id,value=value} end
function sdk.menus.value(id) return (as_table(menu_info().values) or {})[id] end
function sdk.menus.info() return menu_info() end
-- Supply or replace a front-end APT movie by its retail import name (e.g. 'source/controls/panel')
-- with a JSON file in the mod's folder (the format setup exports to assets/private/menu-movies).
-- Every menu importing it is relinked; the newest mod wins; removed when the mod stops.
function sdk.menus.movie(name, path) submit{kind="menu_movie",name=name,path=path} end
-- The world behind an FE screen, by its retail screen id (sdk.menus.info().screens lists them;
-- the pause menu is 'b4b7976b40b3e837'): options
-- {blur=true|false, strength=8.0, step=0.8, tint={90,85,81}, tint_step=15}; unset fields keep
-- retail's values; nil options drop this mod's override. The newest mod wins; removed on stop.
function sdk.menus.backdrop(screen, options) submit{kind="menu_backdrop",screen=screen,options=options} end
-- Add or change a Trick Guide entry: entry 'category' | 'subcategory' | 'trick', key = a retail record's 16 hex
-- digits or the mod's own id; options {label, description, slots={{gesture, button, connector}, ...} (up to 4),
-- animation, parent, order, has_tricks, position, hidden}; unset fields keep the entry's value; nil options drop
-- this mod's change. Mods apply in load order; removed when the mod stops.
function sdk.menus.trick_guide(entry, key, options) submit{kind="menu_trick_guide",entry=entry,key=key,options=options} end
-- Raise a retail popup over the menus (the Sk8Popup movie, or 'small'): key = the mod's id for it; options
-- {description, title (small only), options={'ID_COMMON_YES','ID_COMMON_NO'} (up to 8), kind='standard'|'small',
-- priority (-1000..1000, highest shows), cancelable (B answers 255)}. The choice arrives as on_event
-- {name='menu_popup', key=key, choice=index}; nil options take it down; removed when the mod stops (no event).
function sdk.menus.popup(key, options) submit{kind="menu_popup",key=key,options=options} end
-- Fill the Free Play Skate Profile screen (retail FE 61): page 'career' | 'challenges' (an overall bar; options
-- {title, icon, current, total}, key = the mod's id for the change) or 'stats' | 'personal_bests' (a table row by
-- key; options {label, value (number or text), order, hidden}). Unset fields keep the current value; nil options
-- drop this mod's change. Mods apply in load order; removed when the mod stops.
function sdk.menus.profile(page, key, options) submit{kind="menu_profile",page=page,key=key,options=options} end
function sdk.menus.credits(key, lines) submit{kind="menu_credits",key=key,lines=lines} end
-- The loading screen (FE 52) between maps: this mod's lines and holds (doc 31 "Loading screen (FE 52)").
sdk.loading = { version = 2 }
function sdk.loading.hint(key, line)
  submit{kind="loading_line",key=key,line=line and {panel="hint",title=line.title,text=line.text} or nil}
end
function sdk.loading.coach_frank(key, text) submit{kind="loading_line",key=key,line=text and {panel="coach_frank",text=text} or nil} end
function sdk.loading.stat(key, row) submit{kind="loading_line",key=key,line=row and {panel="stat",label=row.label,value=row.value} or nil} end
function sdk.loading.remove(key) submit{kind="loading_line",key=key} end
function sdk.loading.retail(shown) submit{kind="loading_retail",shown=shown and true or false} end
function sdk.loading.hold(key) submit{kind="loading_hold",key=key,held=true} end
function sdk.loading.release(key) submit{kind="loading_hold",key=key,held=false} end
function sdk.loading.timing(t) submit{kind="loading_timing",show=t and t.show,outro=t and t.outro} end
-- Replace one bitmap of a menu movie by its stable id: the movie's import name plus the bitmap
-- character id (sdk.menus.info().movies.bitmaps lists them), with a PNG in the mod's folder. The
-- image covers the same fill area as the retail bitmap; newest mod wins; removed when the mod stops.
function sdk.menus.bitmap(movie, bitmap, path) submit{kind="menu_bitmap",movie=movie,bitmap=bitmap,path=path} end
