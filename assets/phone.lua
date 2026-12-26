-- PhonePictureSets: shows the picture sets of the phone screen mod in turn.
-- Installed and removed by PD3 Skin Studio. Your own edits are lost when you apply again.
-- The next set is put on after the phone is put away, so the change is not seen. Only the look changes.

local FOLDER = "/Game/Environment/_Common/Interactable/MobilePhone_01/Component/"
local FIRST = "MI_PlayerPhoneScreen"  -- set 1; the others are MI_PlayerPhoneScreenB, C and so on
-- The phone counts as put away after 2 looks without it. Stopping a hack and starting it again hides it for
-- about half a second, so this must be short. Two looks, because one can fail when the game stutters.
local TICK_MS, AWAY, RECENT = 100, 2, 0.15
local LOG_MAX = 150

local logged = 0
local function log(text)
    if logged < LOG_MAX then
        logged = logged + 1
        print("[PhonePictureSets] " .. text .. "\n")
    end
end
local function try(fn)
    local ok, value = pcall(fn)
    return ok and value or nil
end
local function name(object)
    return try(function() return object:IsValid() and object:GetFName():ToString() end) or "none"
end

-- Depending on the UE4SS version a list is a plain table or an array with ForEach, and items may be wrapped.
local function each(list, fn)
    local function visit(item)
        local inner = try(function() return item:get() end)
        fn(name(inner) ~= "none" and inner or item)
    end
    if type(list) == "table" then
        for _, item in pairs(list) do visit(item) end
    elseif list then
        list:ForEach(function(_, item) visit(item) end)
    end
end

local function sets()
    local list = {}
    for n = 0, 25 do
        local short = FIRST .. (n == 0 and "" or string.char(65 + n))
        local material = try(function() return StaticFindObject(FOLDER .. short .. "." .. short) end)
        if name(material) == "none" then break end
        list[#list + 1] = material
    end
    return list
end

-- The game may show a material of its own that is based on one of the sets.
local function is_screen(material)
    for _ = 1, 4 do
        local text = name(material)
        if text == "none" then return false end
        if text:sub(1, #FIRST) == FIRST then return true end
        material = try(function() return material.Parent end)
    end
    return false
end

-- Calls fn for every material slot of the phone that shows the screen. Returns what the phone is made of.
local function screens(tool, fn)
    local seen = {}
    each(tool:K2_GetComponentsByClass(StaticFindObject("/Script/Engine.MeshComponent")), function(mesh)
        for slot = 0, mesh:GetNumMaterials() - 1 do
            local material = mesh:GetMaterial(slot)
            seen[#seen + 1] = name(mesh) .. "/" .. slot .. "=" .. name(material)
            if is_screen(material) then fn(mesh, slot, material) end
        end
    end)
    return table.concat(seen, ", ")
end

local function show(tool, set)
    local done = 0
    local seen = screens(tool, function(mesh, slot, material)
        if name(material:GetClass()) == "MaterialInstanceDynamic" then
            -- The game keeps using this one. State says which of the four screens is shown.
            local state = material:K2_GetScalarParameterValue(FName("State"))
            material:K2_CopyMaterialInstanceParameters(set, false)
            material:SetScalarParameterValue(FName("State"), state)
        else
            mesh:SetMaterial(slot, set)
        end
        done = done + 1
    end)
    return done, seen
end

-- Signs that the phone is out. Which of them the game gives was not known for sure, so all are looked at.
local SIGNS = { "state", "held", "seen" }
local function signs(tool)
    local state, now = tonumber(try(function() return tool.ToolState end)), {}
    now.state = state ~= nil and state >= 1 and state <= 3 -- activated, using, idle
    local held = try(function() return tool.InstigatorCharacter.CurrentEquippable end)
    now.held = name(held) == name(tool)
    now.seen = false
    screens(tool, function(mesh)
        if try(function() return mesh:IsVisible() and mesh:WasRecentlyRendered(RECENT) end) then now.seen = true end
    end)
    return now, state, name(held)
end

local function watch(tool, own)
    ExecuteInGameThreadWithDelay(TICK_MS, function()
        local ok, result = pcall(function()
            if not tool:IsValid() then return "gone" end
            local now, state, held = signs(tool)
            local text = string.format("state=%s held=%s seen=%s", tostring(state), held, tostring(now.seen))
            if text ~= own.text then
                log(own.name .. " " .. text)
                own.text = text
            end
            own.looks = own.looks + 1
            if own.looks == 50 then
                log(own.name .. " is made of " .. screens(tool, function() end) .. " | sets: " .. #sets())
            end
            local out = false
            for _, sign in ipairs(SIGNS) do
                -- A sign that was never off says nothing.
                if not now[sign] then own.known[sign] = true elseif own.known[sign] then out = true end
            end
            if out then
                own.used, own.away = true, 0
            elseif own.used then
                own.away = own.away + 1
                if own.away >= AWAY then
                    own.used, own.away = false, 0
                    local list = sets()
                    if #list < 2 then return "only " .. #list .. " set" end
                    local next = own.set % #list + 1
                    local done, seen = show(tool, list[next])
                    if done > 0 then own.set = next end
                    log(string.format("%s set %d of %d on %d places: %s", own.name, own.set, #list, done, seen))
                end
            end
        end)
        if not ok then
            log("error: " .. tostring(result))
            own.errors = own.errors + 1
        end
        if result and ok then
            if result ~= "gone" then log(own.name .. " stopped: " .. result) end
        elseif own.errors < 5 then
            watch(tool, own)
        end
    end)
end

NotifyOnNewObject("/Script/Starbreeze.SBZPhoneTool", function(tool)
    local text = name(tool)
    if text:find("Default__", 1, true) then return end
    watch(tool, { name = text, set = 1, away = 0, used = false, errors = 0, looks = 0, known = {} })
end)
print("[PhonePictureSets] loaded\n")
