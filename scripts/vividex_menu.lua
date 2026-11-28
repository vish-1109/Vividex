--[[
This file is part of mpv.

mpv is free software; you can redistribute it and/or
modify it under the terms of the GNU Lesser General Public
License as published by the Free Software Foundation; either
version 2.1 of the License, or (at your option) any later version.

mpv is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU Lesser General Public License for more details.

You should have received a copy of the GNU Lesser General Public
License along with mpv.  If not, see <http://www.gnu.org/licenses/>.
]]

local utils = require "mp.utils"
local input = require "mp.input"

local options = {
    history_date_format = "%Y-%m-%d %H:%M:%S",
    hide_history_duplicates = true,
}

require "mp.options".read_options(options, nil, function () end)

local function show_warning(message)
    mp.msg.warn(message)
    if mp.get_property_native("vo-configured") then
        mp.osd_message(message)
    end
end

local function show_error(message)
    mp.msg.error(message)
    if mp.get_property_native("vo-configured") then
        mp.osd_message(message)
    end
end

mp.add_key_binding(nil, "select-playlist", function ()
    local playlist = {}
    local default_item
    local show = mp.get_property_native("osd-playlist-entry")
    local trailing_slash_pattern = mp.get_property("platform") == "windows"
                                   and "[/\\]+$" or "/+$"

    for i, entry in ipairs(mp.get_property_native("playlist")) do
        playlist[i] = entry.title
        if not playlist[i] or show ~= "title" then
            playlist[i] = entry.filename
            if not playlist[i]:find("://") then
                playlist[i] = select(2, utils.split_path(
                    playlist[i]:gsub(trailing_slash_pattern, "")))
            end
        end
        if entry.title and show == "both" then
            playlist[i] = string.format("%s (%s)", entry.title, playlist[i])
        end

        if entry.playing then
            default_item = i
        end
    end

    if #playlist == 0 then
        show_warning("The playlist is empty.")
        return
    end

    input.select({
        prompt = "Select a playlist entry:",
        items = playlist,
        default_item = default_item,
        submit = function (index)
            mp.commandv("playlist-play-index", index - 1)
        end,
    })
end)

local function format_flags(track)
    local flags = ""

    for _, flag in ipairs({
        "default", "forced", "dependent", "visual-impaired", "hearing-impaired",
        "image", "external"
    }) do
        if track[flag] then
            flags = flags .. flag .. " "
        end
    end

    if flags == "" then
        return ""
    end

    return " [" .. flags:sub(1, -2) .. "]"
end

local function format_track(track)
    local bitrate = track["demux-bitrate"] or track["hls-bitrate"]

    return (track.selected and "●" or "○") ..
        (track.title and " " .. track.title or "") ..
        " (" .. (
            (track.lang and track.lang .. " " or "") ..
            (track.codec and track.codec .. " " or "") ..
            (track["demux-w"] and track["demux-w"] .. "x" .. track["demux-h"]
             .. " " or "") ..
            (track["demux-fps"] and not track.image
             and string.format("%.4f", track["demux-fps"]):gsub("%.?0*$", "") ..
             " fps " or "") ..
            (track["demux-channel-count"] and track["demux-channel-count"] ..
             "ch " or "") ..
            (track["codec-profile"] and track.type == "audio"
             and track["codec-profile"] .. " " or "") ..
            (track["demux-samplerate"] and track["demux-samplerate"] / 1000 ..
             " kHz " or "") ..
            (bitrate and string.format("%.0f", bitrate / 1000) ..
             " kbps " or "")
        ):sub(1, -2) .. ")" .. format_flags(track)
end

mp.add_key_binding(nil, "select-track", function ()
    local tracks = {}

    for i, track in ipairs(mp.get_property_native("track-list")) do
        tracks[i] = (track.image and "Image" or
                     track.type:sub(1, 1):upper() .. track.type:sub(2)) .. ": " ..
                    format_track(track)
    end

    if #tracks == 0 then
        show_warning("No available tracks.")
        return
    end

    input.select({
        prompt = "Select a track:",
        items = tracks,
        submit = function (id)
            local track = mp.get_property_native("track-list/" .. id - 1)
            if track then
                mp.set_property(track.type, track.selected and "no" or track.id)
            end
        end,
    })
end)

local function select_track(property, type, prompt, warning)
    local tracks = {}
    local items = {}
    local default_item
    local track_id = mp.get_property_native(property)

    for _, track in ipairs(mp.get_property_native("track-list")) do
        if track.type == type then
            tracks[#tracks + 1] = track
            items[#items + 1] = format_track(track)

            if track.id == track_id then
                default_item = #items
            end
        end
    end

    if #items == 0 then
        show_warning(warning)
        return
    end

    input.select({
        prompt = prompt,
        items = items,
        default_item = default_item,
        submit = function (id)
            mp.set_property(property, tracks[id].selected and "no" or tracks[id].id)
        end,
    })
end

mp.add_key_binding(nil, "select-sid", function ()
    local tracks = {}
    local items = {}
    local default_item
    local track_id = mp.get_property_native("sid")

    for _, track in ipairs(mp.get_property_native("track-list") or {}) do
        if track.type == "sub" then
            tracks[#tracks + 1] = track
            items[#items + 1] = format_track(track)

            if track.id == track_id then
                default_item = #items
            end
        end
    end

    local add_sub_idx = #items + 1
    items[add_sub_idx] = "[+] Load external subtitle... (Ctrl+S)"

    if #tracks == 0 then
        default_item = add_sub_idx
    end

    input.select({
        prompt = "Select a subtitle track:",
        items = items,
        default_item = default_item,
        submit = function (id)
            if id == add_sub_idx then
                input.terminate()
                mp.commandv("script-message", "vividex-open-subtitles")
            else
                mp.set_property("sid", tracks[id].selected and "no" or tracks[id].id)
            end
        end,
    })
end)

mp.add_key_binding(nil, "add-sub-file", function ()
    input.terminate()
    mp.commandv("script-message", "vividex-open-subtitles")
end)

mp.add_key_binding(nil, "select-sub-delay", function ()
    local cur_delay = mp.get_property_number("sub-delay", 0.0)
    local presets = {
        {delay = 0.0, label = "Reset Delay (0.0s)"},
        {delay = -5.0, label = "-5.0s (Earlier)"},
        {delay = -2.0, label = "-2.0s (Earlier)"},
        {delay = -1.0, label = "-1.0s (Earlier)"},
        {delay = -0.5, label = "-0.5s (Earlier)"},
        {delay = -0.2, label = "-200ms (Earlier)"},
        {delay = -0.1, label = "-100ms (Earlier)"},
        {delay = 0.1, label = "+100ms (Later)"},
        {delay = 0.2, label = "+200ms (Later)"},
        {delay = 0.5, label = "+0.5s (Later)"},
        {delay = 1.0, label = "+1.0s (Later)"},
        {delay = 2.0, label = "+2.0s (Later)"},
        {delay = 5.0, label = "+5.0s (Later)"},
    }

    local items = {}
    local default_item = 1
    for i, p in ipairs(presets) do
        local is_cur = math.abs(p.delay - cur_delay) < 0.03
        if is_cur then
            items[i] = "✔ " .. p.label
            default_item = i
        else
            items[i] = "   " .. p.label
        end
    end
    local nudge_minus = #items + 1
    items[nudge_minus] = "   [Nudge] -100 ms (Key: Z)"
    local nudge_plus = #items + 1
    items[nudge_plus] = "   [Nudge] +100 ms (Key: X)"

    local prompt_str = string.format("Subtitle Delay (Current: %+.1f s / %+.0f ms):", cur_delay, cur_delay * 1000)
    input.select({
        prompt = prompt_str,
        items = items,
        default_item = default_item,
        submit = function (id)
            if id == nudge_minus then
                mp.commandv("add", "sub-delay", -0.1)
            elseif id == nudge_plus then
                mp.commandv("add", "sub-delay", 0.1)
            else
                local chosen = presets[id].delay
                mp.set_property_number("sub-delay", chosen)
                local msg = (chosen == 0.0) and "Sub delay: 0 ms (Reset)" or string.format("Sub delay: %+.0f ms", chosen * 1000)
                mp.osd_message(msg, 3)
            end
        end,
    })
end)

mp.add_key_binding(nil, "select-sub-scale", function ()
    local cur_scale = mp.get_property_number("sub-scale", 1.0)
    local presets = {
        {scale = 0.70, label = "70% (Tiny)"},
        {scale = 0.85, label = "85% (Small)"},
        {scale = 1.00, label = "100% (Normal)"},
        {scale = 1.15, label = "115% (Medium)"},
        {scale = 1.30, label = "130% (Large)"},
        {scale = 1.50, label = "150% (Extra Large)"},
    }

    local items = {}
    local default_item = 3
    for i, p in ipairs(presets) do
        local is_cur = math.abs(p.scale - cur_scale) < 0.04
        if is_cur then
            items[i] = "✔ " .. p.label
            default_item = i
        else
            items[i] = "   " .. p.label
        end
    end

    local prompt_str = string.format("Subtitle Size (Current: %.0f%%):", cur_scale * 100)
    input.select({
        prompt = prompt_str,
        items = items,
        default_item = default_item,
        submit = function (id)
            local chosen = presets[id].scale
            mp.set_property_number("sub-scale", chosen)
            mp.osd_message(string.format("Sub scale: %.0f%%", chosen * 100), 3)
        end,
    })
end)

mp.add_key_binding(nil, "select-secondary-sid", function ()
    select_track("secondary-sid", "sub", "Select a secondary subtitle:",
                 "No available subtitles.")
end)

mp.add_key_binding(nil, "select-aid", function ()
    select_track("aid", "audio", "Select an audio track:",
                 "No available audio tracks.")
end)

mp.add_key_binding(nil, "select-vid", function ()
    select_track("vid", "video", "Select a video track:",
                 "No available video tracks.")
end)

local function format_time(t, duration)
    local h = math.floor(t / (60 * 60))
    t = t - (h * 60 * 60)
    local m = math.floor(t / 60)
    local s = t - (m * 60)

    if duration >= 60 * 60 or h > 0 then
        return string.format("%.2d:%.2d:%.2d", h, m, s)
    end

    return string.format("%.2d:%.2d", m, s)
end

mp.add_key_binding(nil, "select-chapter", function ()
    local chapters = {}
    local default_item = mp.get_property_native("chapter")

    if default_item == nil then
        show_warning("No available chapters.")
        return
    end

    local duration = mp.get_property_native("duration", math.huge)

    for i, chapter in ipairs(mp.get_property_native("chapter-list")) do
        chapters[i] = format_time(chapter.time, duration) .. " " .. chapter.title
    end

    input.select({
        prompt = "Select a chapter:",
        items = chapters,
        default_item = default_item > -1 and default_item + 1,
        submit = function (chapter)
            mp.set_property("chapter", chapter - 1)
        end,
    })
end)

mp.add_key_binding(nil, "select-edition", function ()
    local edition_list = mp.get_property_native("edition-list")

    if edition_list == nil or #edition_list < 2 then
        show_warning("No available editions.")
        return
    end

    local editions = {}

    for i, edition in ipairs(edition_list) do
        editions[i] = edition.title or ("Edition " .. edition.id + 1)
    end

    input.select({
        prompt = "Select an edition:",
        items = editions,
        default_item = mp.get_property_native("current-edition") + 1,
        submit = function (edition)
            mp.set_property("edition", edition - 1)
        end,
    })
end)

mp.add_key_binding(nil, "select-subtitle-line", function ()
    local sub = mp.get_property_native("current-tracks/sub")

    if sub == nil then
        show_warning("No subtitle is loaded.")
        return
    end

    if sub.external and sub["external-filename"]:find("^edl://") then
        sub["external-filename"] = sub["external-filename"]:match('https?://.*')
                                   or sub["external-filename"]
    end

    local cmd = {
        name = "subprocess",
        capture_stdout = true,
        args = sub.external
            and {"ffmpeg", "-loglevel", "error", "-i", sub["external-filename"],
                 "-f", "lrc", "-map_metadata", "-1", "-fflags", "+bitexact", "-"}
            or {"ffmpeg", "-loglevel", "error", "-i", mp.get_property("path"),
                "-map", "s:" .. sub["id"] - 1, "-f", "lrc", "-map_metadata",
                "-1", "-fflags", "+bitexact", "-"}
    }

    mp.command_native_async(cmd, function (success, r, error)
        if not success then
            show_error("Failed to extract subtitles.")
            return
        end

        if r.error_string == "init" then
            show_error("Failed to extract subtitles: ffmpeg not found.")
            return
        elseif r.status ~= 0 then
            show_error("Failed to extract subtitles.")
            return
        end

        local sub_lines = {}
        local sub_times = {}
        local default_item
        local delay = mp.get_property_native("sub-delay") or 0
        local time_pos = (mp.get_property_native("time-pos") or 0) - delay
        local duration = mp.get_property_native("duration", math.huge)

        -- Strip HTML and ASS tags.
        for line in (r.stdout or ""):gsub("<.->", ""):gsub("{\\.-}", ""):gmatch("[^\n]+") do
            -- ffmpeg outputs LRCs with minutes > 60 instead of adding hours.
            sub_times[#sub_times + 1] = line:match("%d+") * 60 + line:match(":([%d%.]*)")
            sub_lines[#sub_lines + 1] = format_time(sub_times[#sub_times], duration) ..
                                        " " .. line:gsub(".*]", "", 1)

            if sub_times[#sub_times] <= time_pos then
                default_item = #sub_times
            end
        end

        input.select({
            prompt = "Select a line to seek to:",
            items = sub_lines,
            default_item = default_item,
            submit = function (index)
                -- Add an offset to seek to the correct line while paused without a
                -- video track.
                if mp.get_property_native("current-tracks/video/image") ~= false then
                    delay = delay + 0.1
                end

                mp.commandv("seek", sub_times[index] + delay, "absolute")
            end,
        })
    end)
end)

mp.add_key_binding(nil, "select-audio-device", function ()
    local devices = mp.get_property_native("audio-device-list") or {}
    local items = {}
    -- This is only useful if an --audio-device has been explicitly set,
    -- otherwise its value is just auto and there is no current-audio-device
    -- property.
    local selected_device = mp.get_property("audio-device")
    local default_item

    if #devices == 0 then
        show_warning("No available audio devices.")
        return
    end

    for i, device in ipairs(devices) do
        items[i] = device.name .. " (" .. device.description .. ")"

        if device.name == selected_device then
            default_item = i
        end
    end

    input.select({
        prompt = "Select an audio device:",
        items = items,
        default_item = default_item,
        submit = function (id)
            mp.set_property("audio-device", devices[id].name)
        end,
    })
end)

local function format_history_entry(entry)
    local status
    status, entry.time = pcall(os.date, options.history_date_format, entry.time)

    if not status then
        mp.msg.warn(entry.time)
    end

    local item = "(" .. entry.time .. ") "

    if entry.title then
        return item .. entry.title .. " (" .. entry.path .. ")"
    end

    if entry.path:find("://") then
        return item .. entry.path
    end

    local directory, filename = utils.split_path(entry.path)

    return item .. filename .. " (" .. directory .. ")"
end

mp.add_key_binding(nil, "select-watch-history", function ()
    local history_file_path = mp.command_native(
        {"expand-path", mp.get_property("watch-history-path")})
    local history_file, error_message = io.open(history_file_path)
    if not history_file then
        show_warning(mp.get_property_native("save-watch-history")
                     and error_message
                     or "Enable --save-watch-history to jump to recently played files.")
        return
    end

    local all_entries = {}
    local line_num = 1
    for line in history_file:lines() do
        local entry = utils.parse_json(line)
        if entry and entry.path then
            all_entries[#all_entries + 1] = entry
        else
            mp.msg.warn(history_file_path .. ": Parse error at line " .. line_num)
        end
        line_num = line_num + 1
    end
    history_file:close()

    local entries = {}
    local items = {}
    local seen = {}

    for i = #all_entries, 1, -1 do
        local entry = all_entries[i]
        if not seen[entry.path] or not options.hide_history_duplicates then
            seen[entry.path] = true
            entries[#entries + 1] = entry
            items[#items + 1] = format_history_entry(entry)
        end
    end

    items[#items+1] = "Clear history"

    input.select({
        prompt = "Select a file:",
        items = items,
        submit = function (i)
            if entries[i] then
                mp.commandv("loadfile", entries[i].path)
                return
            end

            error_message = select(2, os.remove(history_file_path))
            if error_message then
                show_error(error_message)
            else
                mp.osd_message("History cleared.")
            end
        end,
    })
end)

mp.add_key_binding(nil, "select-watch-later", function ()
    local watch_later_dir = mp.get_property("current-watch-later-dir")

    if not watch_later_dir then
        show_warning("No watch later files found.")
        return
    end

    local watch_later_files = {}

    for i, file in ipairs(utils.readdir(watch_later_dir, "files") or {}) do
        watch_later_files[i] = watch_later_dir .. "/" .. file
    end

    if #watch_later_files == 0 then
        show_warning("No watch later files found.")
        return
    end

    local files = {}
    for _, watch_later_file in pairs(watch_later_files) do
        local file_handle = io.open(watch_later_file)
        if file_handle then
            local line = file_handle:read()
            if line and line ~= "# redirect entry" and line:find("^#") then
                local info = utils.file_info(watch_later_file)
                if info then
                    files[#files + 1] = {line:sub(3), info.mtime}
                end
            end
            file_handle:close()
        end
    end

    if #files == 0 then
        show_warning(mp.get_property_native("write-filename-in-watch-later-config")
            and "No watch later files found."
            or "Enable --write-filename-in-watch-later-config to select recent files.")
        return
    end

    table.sort(files, function (i, j)
        return i[2] > j[2]
    end)

    local items = {}
    for i, file in ipairs(files) do
        items[i] = os.date("(%Y-%m-%d) ", file[2]) .. file[1]
    end

    input.select({
        prompt = "Select a file:",
        items = items,
        submit = function (i)
            mp.commandv("loadfile", files[i][1])
        end,
    })
end)

mp.add_key_binding(nil, "select-binding", function ()
    local bindings = {}

    for _, binding in pairs(mp.get_property_native("input-bindings")) do
        if binding.priority >= 0 and (
               bindings[binding.key] == nil or
               (bindings[binding.key].is_weak and not binding.is_weak) or
               (binding.is_weak == bindings[binding.key].is_weak and
                binding.priority > bindings[binding.key].priority)
        ) then
            bindings[binding.key] = binding
        end
    end

    local items = {}
    for _, binding in pairs(bindings) do
        if binding.cmd ~= "ignore" then
            items[#items + 1] = binding.key .. " " .. binding.cmd
        end
    end

    table.sort(items)

    input.select({
        prompt = "Select a binding:",
        items = items,
        submit = function (i)
            mp.command(items[i]:gsub("^.- ", ""))
        end,
    })
end)

local properties = {}

local function add_property(property, value)
    value = value or mp.get_property_native(property)

    if type(value) == "table" and next(value) then
        for key, val in pairs(value) do
            add_property(property .. "/" .. key, val)
        end
    else
        properties[#properties + 1] = property .. ": " .. utils.to_string(value)
    end
end

mp.add_key_binding(nil, "show-properties", function ()
    properties = {}

    -- Don't log errors for renamed and removed properties.
    local msg_level_backup = mp.get_property("msg-level")
    mp.set_property("msg-level", msg_level_backup == "" and "cplayer=no"
                                 or msg_level_backup .. ",cplayer=no")

    for _, property in pairs(mp.get_property_native("property-list")) do
        add_property(property)
    end

    mp.set_property("msg-level", msg_level_backup)

    add_property("current-tracks/audio")
    add_property("current-tracks/video")
    add_property("current-tracks/sub")
    add_property("current-tracks/sub2")

    table.sort(properties)

    input.select({
        prompt = "Inspect a property:",
        items = properties,
        submit = function (i)
            if mp.get_property_native("vo-configured") then
                mp.commandv("expand-properties", "show-text",
                            (#properties[i] > 100 and
                             "${osd-ass-cc/0}{\\fs9}${osd-ass-cc/1}" or "") ..
                            "$>" .. properties[i], 20000)
            else
                mp.msg.info(properties[i])
            end
        end,
    })
end)


local current_audio_profile = "pure"

mp.add_key_binding(nil, "select-tone-mapping", function ()
    local curves = {
        {name = "auto", label = "Off / Auto (Default movie colors)"},
        {name = "mobius", label = "Mobius (Balanced highlights & natural midtones)"},
        {name = "hable", label = "Hable (Filmic: Uncharted 2 high-contrast deep blacks)"},
        {name = "reinhard", label = "Reinhard (Photographic: soft highlight roll-off)"},
        {name = "bt.2446a", label = "BT.2446a (ITU Television broadcast standard)"},
        {name = "bt.2390", label = "BT.2390 (EBU / SMPTE HDR reference standard)"},
        {name = "spline", label = "Spline (High-precision perceptual spline)"},
        {name = "clip", label = "Clip (Hard clip at display peak)"},
    }

    local current_curve = mp.get_property("tone-mapping", "auto")
    local items = {}
    local default_item = 1

    for i, c in ipairs(curves) do
        if c.name == current_curve then
            items[i] = "✔ " .. c.label
            default_item = i
        else
            items[i] = "   " .. c.label
        end
    end

    input.select({
        prompt = "Select Tone-Mapping Curve:",
        items = items,
        default_item = default_item,
        submit = function (id)
            local selected = curves[id].name
            mp.set_property("tone-mapping", selected)
            local label = (selected == "auto") and "OFF (Default Colors)" or selected:upper()
            mp.osd_message("Tone-Mapping: " .. label, 3)
        end,
    })
end)

local audio_profiles = {
    {
        id = "pure",
        label = "Pure Theatrical (Audiophile Direct - Untouched Studio Master)",
        short_name = "Pure Theatrical (Direct)",
        filter = "",
    },
    {
        id = "dialogue",
        label = "Dialogue Enhancer (Voice Clarity Boost - Crisp Dialogue & Whispers)",
        short_name = "Dialogue Enhancer (Voice Boost)",
        filter = "lavfi=[equalizer=f=1800:width_type=o:w=1.8:g=5,equalizer=f=3000:width_type=o:w=1.5:g=3,dynaudnorm=f=75:g=15:p=0.65]",
    },
    {
        id = "night",
        label = "Dynamic Cinema Normalizer (Loud & Clear / Night Mode)",
        short_name = "Dynamic Normalizer (Loud & Clear)",
        filter = "lavfi=[dynaudnorm=f=75:g=25:p=0.60]",
    },
    {
        id = "cinema",
        label = "JBL Cinema Impact (Bass Rumble & Foley Detail for Headphones/IEMs)",
        short_name = "JBL Cinema Impact (Bass + Detail)",
        filter = "lavfi=[bass=g=3.5:f=100,treble=g=2.5:f=10000]",
    },
}

local function apply_audio_profile(chosen)
    current_audio_profile = chosen.id
    if chosen.filter == "" then
        mp.commandv("af", "remove", "@vividex_audio")
        mp.osd_message("Audio Profile: " .. chosen.short_name, 3)
    else
        mp.commandv("af", "set", "@vividex_audio:" .. chosen.filter)
        mp.osd_message("Audio Profile: " .. chosen.short_name, 3)
    end
end

mp.add_key_binding(nil, "select-audio-profile", function ()
    local items = {}
    local default_item = 1

    for i, p in ipairs(audio_profiles) do
        if p.id == current_audio_profile then
            items[i] = "✔ " .. p.label
            default_item = i
        else
            items[i] = "   " .. p.label
        end
    end

    input.select({
        prompt = "Select Cinema Audio Profile:",
        items = items,
        default_item = default_item,
        submit = function (id)
            apply_audio_profile(audio_profiles[id])
        end,
    })
end)

mp.add_key_binding(nil, "cycle-audio-profile", function ()
    local next_idx = 1
    for i, p in ipairs(audio_profiles) do
        if p.id == current_audio_profile then
            next_idx = (i % #audio_profiles) + 1
            break
        end
    end
    apply_audio_profile(audio_profiles[next_idx])
end)


mp.add_key_binding(nil, "select-contrast-recovery", function ()
    local levels = {
        {val = 0.0, label = "Disabled (Off: Standard linear tone expansion)"},
        {val = 0.3, label = "Level 0.3 (Subtle local contrast recovery)"},
        {val = 0.5, label = "Level 0.5 (Medium local contrast recovery)"},
        {val = 0.8, label = "Level 0.8 (Strong local contrast recovery)"},
    }

    local current = mp.get_property_number("hdr-contrast-recovery", 0.0)
    local items = {}
    local default_item = 1

    for i, lvl in ipairs(levels) do
        if math.abs(lvl.val - current) < 0.1 then
            items[i] = "✔ " .. lvl.label
            default_item = i
        else
            items[i] = "   " .. lvl.label
        end
    end

    input.select({
        prompt = "Select HDR Contrast Recovery Level:",
        items = items,
        default_item = default_item,
        submit = function (id)
            local chosen = levels[id].val
            mp.set_property_number("hdr-contrast-recovery", chosen)
            local msg = (chosen > 0) and ("HDR Contrast Recovery: Level " .. chosen) or "HDR Contrast Recovery: Disabled"
            mp.osd_message(msg, 3)
        end,
    })
end)

local function update_zoom(delta_scale)
    local cur_zoom = mp.get_property_number("video-zoom", 0.0)
    local cur_scale = (2.0 ^ cur_zoom)
    
    local new_scale
    if delta_scale == 0 then
        new_scale = 1.0
    else
        new_scale = cur_scale + delta_scale
    end

    -- Clamp between 0.5x (50%) and 4.0x (400%)
    if new_scale < 0.5 then new_scale = 0.5 end
    if new_scale > 4.0 then new_scale = 4.0 end

    -- Snap to 1.0 within threshold
    if math.abs(new_scale - 1.0) < 0.02 then
        new_scale = 1.0
        mp.set_property_number("video-zoom", 0.0)
        mp.set_property_number("video-pan-x", 0.0)
        mp.set_property_number("video-pan-y", 0.0)
        mp.osd_message("Zoom: 100% (Original)", 2)
        return
    end

    local new_zoom = math.log(new_scale) / math.log(2.0)
    mp.set_property_number("video-zoom", new_zoom)
    
    local percent = math.floor(new_scale * 100 + 0.5)
    local extra = ""
    if percent >= 132 and percent <= 138 then
        extra = " (Crop 2.39:1 Black Bars / Fill Screen)"
    end
    mp.osd_message("Zoom: " .. percent .. "%" .. extra, 2)
end

mp.add_key_binding(nil, "zoom-in", function ()
    update_zoom(0.05)
end)

mp.add_key_binding(nil, "zoom-out", function ()
    update_zoom(-0.05)
end)

mp.add_key_binding(nil, "zoom-reset", function ()
    update_zoom(0)
end)

mp.add_key_binding(nil, "select-zoom", function ()
    local presets = {
        {scale = 1.00, label = "100% (Original aspect ratio / letterboxed)"},
        {scale = 1.10, label = "110% Zoom (Slight crop)"},
        {scale = 1.20, label = "120% Zoom (Medium crop)"},
        {scale = 1.344, label = "134% Zoom (Full crop: 2.39:1 to 16:9 full-screen)"},
        {scale = 1.50, label = "150% Zoom (Close-up)"},
    }

    local cur_zoom = mp.get_property_number("video-zoom", 0.0)
    local cur_scale = (2.0 ^ cur_zoom)
    local items = {}
    local default_item = 1

    for i, p in ipairs(presets) do
        if math.abs(p.scale - cur_scale) < 0.04 then
            items[i] = "✔ " .. p.label
            default_item = i
        else
            items[i] = "   " .. p.label
        end
    end
    items[#items + 1] = "   Reset Zoom & Pan (100%)"

    input.select({
        prompt = "Select Video Zoom / Crop:",
        items = items,
        default_item = default_item,
        submit = function (id)
            if id > #presets then
                update_zoom(0)
            else
                local chosen = presets[id].scale
                if chosen == 1.0 then
                    update_zoom(0)
                else
                    local z = math.log(chosen) / math.log(2.0)
                    mp.set_property_number("video-zoom", z)
                    local percent = math.floor(chosen * 100 + 0.5)
                    local extra = (percent >= 132 and percent <= 138) and " (Crop Black Bars / Fill Screen)" or ""
                    mp.osd_message("Zoom: " .. percent .. "%" .. extra, 2)
                end
            end
        end,
    })
end)

mp.add_key_binding(nil, "open-url-dialog", function ()
    mp.commandv("script-message", "vividex-open-url")
end)

mp.add_key_binding(nil, "select-ytdl-quality", function ()
    local formats = {
        {name = "bestvideo[height<=?1080]+bestaudio/best", label = "1080p FHD (Recommended: 60fps & best audio)"},
        {name = "bestvideo[height<=?720]+bestaudio/best", label = "720p HD (Low power & smooth playback)"},
        {name = "bestvideo[height<=?1440]+bestaudio/best", label = "1440p 2K QHD (Crisp detail)"},
        {name = "bestvideo+bestaudio/best", label = "Maximum Available (4K / 8K Uncapped)"},
        {name = "bestvideo[height<=?480]+bestaudio/best", label = "480p SD (Data Saver)"},
        {name = "bestaudio/best", label = "Audio Only (Podcasts & Music)"},
    }

    local current_fmt = mp.get_property("ytdl-format", "bestvideo[height<=?1080]+bestaudio/best")
    local items = {}
    local default_item = 1

    for i, f in ipairs(formats) do
        if f.name == current_fmt then
            items[i] = "✔ " .. f.label
            default_item = i
        else
            items[i] = "   " .. f.label
        end
    end

    input.select({
        prompt = "Select Stream Video Quality:",
        items = items,
        default_item = default_item,
        submit = function (id)
            local selected = formats[id].name
            mp.set_property("ytdl-format", selected)
            local short_label = formats[id].label:match("^([^%(]+)") or formats[id].label
            mp.osd_message("Stream Quality: " .. short_label, 3)
        end,
    })
end)

mp.add_key_binding(nil, "select-dv-info", function ()
    local vp = mp.get_property_native("video-params")
    if not vp then
        mp.osd_message("No video currently active", 2)
        return
    end

    local tone_curve = mp.get_property("tone-mapping", "auto")
    local gamut_mode = mp.get_property("gamut-mapping-mode", "auto")
    local matrix = vp["colormatrix"] or "unknown"
    local prim = vp["primaries"] or "unknown"
    local gamma = vp["gamma"] or "unknown"
    local max_luma = vp["max-luma"] or 0
    local is_hdr = (gamma == "pq" or gamma == "hlg")
    local is_dv = (matrix == "dolbyvision" or matrix == "ipt" or matrix:find("dovi") ~= nil)

    local format_str = "Standard SDR"
    if is_dv then
        format_str = "Dolby Vision (ICtCp / IPTPQc2)"
    elseif is_hdr then
        format_str = "HDR10 (SMPTE ST 2084 / BT.2020)"
    end

    local cr_val = mp.get_property_number("hdr-contrast-recovery", 0.0)
    local cr_str = (cr_val > 0.0) and ("Enabled (" .. cr_val .. ")") or "Disabled"
    local tone_curve_label = (tone_curve == "auto") and "OFF (Default Colors)" or tone_curve:upper()

    local dv_items = {
        "Format: " .. format_str,
        "Color Primaries: " .. prim:upper(),
        "Color Matrix: " .. matrix,
        "Transfer Curve: " .. gamma:upper(),
        "Mastering Peak: " .. (max_luma > 0 and (math.floor(max_luma) .. " nits") or "N/A"),
        "Active Tone-Mapping: " .. tone_curve_label,
        "Gamut Mapping Mode: " .. gamut_mode:upper(),
        "--> Toggle Gamut Mapping (Auto / Perceptual / Relative)",
        "--> Toggle HDR Contrast Recovery (Off / 0.3 / 0.5)",
    }

    input.select({
        prompt = "Dolby Vision & HDR Color Controls:",
        items = dv_items,
        submit = function (id)
            if id == 8 then
                local current = mp.get_property("gamut-mapping-mode", "auto")
                local next_m = "perceptual"
                if current == "perceptual" then
                    next_m = "relative"
                elseif current == "relative" then
                    next_m = "auto"
                end
                mp.set_property("gamut-mapping-mode", next_m)
                mp.osd_message("Gamut Mapping: " .. next_m:upper(), 3)
            elseif id == 9 then
                local current = mp.get_property_number("hdr-contrast-recovery", 0.0)
                local next_cr = 0.3
                if current >= 0.45 then
                    next_cr = 0.0
                elseif current >= 0.15 then
                    next_cr = 0.5
                else
                    next_cr = 0.3
                end
                mp.set_property_number("hdr-contrast-recovery", next_cr)
                local msg = (next_cr > 0) and ("HDR Contrast Recovery: Level " .. next_cr) or "HDR Contrast Recovery: Disabled"
                mp.osd_message(msg, 3)
            end
        end,
    })
end)

mp.add_key_binding(nil, "cycle-tone-mapping", function ()
    local order = {"auto", "mobius", "hable", "reinhard", "bt.2446a"}
    local current = mp.get_property("tone-mapping", "auto")
    local next_idx = 1
    for i, c in ipairs(order) do
        if c == current then
            next_idx = (i % #order) + 1
            break
        end
    end
    local selected = order[next_idx]
    mp.set_property("tone-mapping", selected)
    local label = (selected == "auto") and "OFF (Default Colors)" or selected:upper()
    mp.osd_message("Tone-Mapping: " .. label, 3)
end)

mp.add_key_binding(nil, "menu", function ()
    local sub_track_count = 0
    local audio_track_count = 0
    local video_track_count = 0
    local text_sub_selected = false
    local is_disc = mp.get_property("current-demuxer") == "disc"

    local image_sub_codecs = {["dvd_subtitle"] = true, ["hdmv_pgs_subtitle"] = true}

    for _, track in pairs(mp.get_property_native("track-list")) do
        if track.type == "sub" then
            sub_track_count = sub_track_count + 1

            if track["main-selection"] == 0 and not image_sub_codecs[track.codec] then
                text_sub_selected = true
            end
        elseif track.type == "audio" then
            audio_track_count = audio_track_count + 1
        elseif track.type == "video" then
            video_track_count = video_track_count + 1
        end
    end

    local menu = {
        {"Subtitles", "script-binding vividex_menu/select-sid", true},
        {"Load external subtitle... (Ctrl+S)", "script-binding vividex_menu/add-sub-file", mp.get_property("filename") ~= nil},
        {"Subtitle delay (Z / X)", "script-binding vividex_menu/select-sub-delay", sub_track_count > 0},
        {"Subtitle size", "script-binding vividex_menu/select-sub-scale", sub_track_count > 0},
        {"Secondary subtitles", "script-binding vividex_menu/select-secondary-sid", sub_track_count > 1},
        {"Subtitle lines", "script-binding vividex_menu/select-subtitle-line", text_sub_selected},
        {"Audio tracks", "script-binding vividex_menu/select-aid", audio_track_count > 1},
        {"Video tracks", "script-binding vividex_menu/select-vid", video_track_count > 1},
        {"Chapters", "script-binding vividex_menu/select-chapter", mp.get_property_native("chapter-list/count", 0) > 0},
        {is_disc and "Titles" or "Editions", "script-binding vividex_menu/select-edition",
         mp.get_property_native("edition-list/count", 0) > 1},
        {"Audio devices", "script-binding vividex_menu/select-audio-device", audio_track_count > 0},
        {"Key bindings", "script-binding vividex_menu/select-binding", true},
        {"History", "script-binding vividex_menu/select-watch-history", true},
        {"Watch later", "script-binding vividex_menu/select-watch-later", true},
        {"Stats for nerds", "script-binding stats/display-page-1-toggle", true},
        {"File info", "script-binding stats/display-page-5-toggle", mp.get_property("filename")},
        {"Stream online video... (U)", "script-binding vividex_menu/open-url-dialog", true},
        {"Stream video quality", "script-binding vividex_menu/select-ytdl-quality", true},
        {"Tone-mapping curve", "script-binding vividex_menu/select-tone-mapping", true},
        {"HDR contrast recovery", "script-binding vividex_menu/select-contrast-recovery", true},
        {"Cinema audio profiles (N)", "script-binding vividex_menu/select-audio-profile", true},
        {"Dolby Vision & HDR info", "script-binding vividex_menu/select-dv-info", true},
        {"Video zoom & crop (E / Q)", "script-binding vividex_menu/select-zoom", true},
        {"Help", "script-binding stats/display-page-4-toggle", true},
    }

    local labels = {}
    local commands = {}

    for _, entry in ipairs(menu) do
        if entry[3] then
            labels[#labels + 1] = entry[1]
            commands[#commands + 1] = entry[2]
        end
    end

    input.select({
        prompt = "",
        items = labels,
        keep_open = true,
        submit = function (i)
            mp.command(commands[i])

            if not commands[i]:find("^script%-binding vividex_menu/") then
                input.terminate()
            end
        end,
    })
end)

-- Dynamic codec adaptation for Haswell:
-- Full deblocking on standard SDR / 1080p / 720p content for pristine color & edge accuracy.
-- High-throughput loop filter skipping ONLY for heavy 4K media (like Salaar) to ensure real-time 60fps playback.
mp.observe_property("video-params", "native", function (_, vp)
    if not vp then return end
    local w = vp.w or vp.dw or 0
    local h = vp.h or vp.dh or 0
    if w >= 3840 or h >= 2160 then
        mp.set_property("vd-lavc-skiploopfilter", "all")
    else
        mp.set_property("vd-lavc-skiploopfilter", "default")
    end
end)

-- Auto-loop short clips, reels, and songs (< 5 min); longer videos end cleanly
mp.observe_property("duration", "number", function (_, dur)
    if dur and dur > 0 and dur < 300 then
        mp.set_property("loop-file", "inf")
    else
        mp.set_property("loop-file", "no")
    end
end)

