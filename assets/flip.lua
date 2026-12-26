-- PillowRandomFlip: turns every second thrown pillow over, so front and back take turns. The first one shows the front.
-- Installed and removed by PD3 Skin Studio. Your own edits are lost when you apply again.
-- Only the visible mesh turns. Collision, position and network sync are not touched.

local THICKNESS = 0 --[[THICKNESS]]  -- cm, keeps a flipped pillow at the same height
local DELAY_MS, TRIES = 30, 20       -- wait until the bag has its model
local LOG_MAX = 60

local logged = 0
local function log(text)
    if logged < LOG_MAX then
        logged = logged + 1
        print("[PillowRandomFlip] " .. text .. "\n")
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

local function asset(mesh)
    return name(try(function() return mesh:GetSkeletalMeshAsset() end))
end

local function pillow(bag)
    local found, seen = nil, {}
    each(bag:K2_GetComponentsByClass(StaticFindObject("/Script/Engine.MeshComponent")), function(mesh)
        local model = asset(mesh)
        seen[#seen + 1] = name(mesh) .. "=" .. model
        if not found and model:find("MoneyBag", 1, true) then found = mesh end
    end)
    return found, table.concat(seen, ", ")
end

local function pose(mesh)
    return try(function()
        local r, l = mesh.RelativeRotation, mesh.RelativeLocation
        return string.format("rot=%.0f/%.0f/%.0f loc=%.1f/%.1f/%.1f", r.Pitch, r.Yaw, r.Roll, l.X, l.Y, l.Z)
    end) or "?"
end

local function flip(mesh)
    -- X is width, Y is length, Z is thickness with Z=0 at the bottom. Turn around the long axis (Y).
    local depth = THICKNESS * mesh.RelativeScale3D.Z
    mesh:K2_AddLocalRotation({ Pitch = 180, Yaw = 0, Roll = 0 }, false, {}, true)
    mesh:K2_AddLocalOffset({ X = 0, Y = 0, Z = -depth }, false, {}, true)
end

local throws = 0
local function handle(bag, left)
    ExecuteInGameThreadWithDelay(DELAY_MS, function()
        local ok, result = pcall(function()
            if not bag:IsValid() or name(bag):find("Default__", 1, true) then return "skip" end
            local mesh, seen = pillow(bag)
            if not mesh then
                if left <= 1 then log("no pillow on " .. name(bag) .. ": " .. seen) end
                return "wait"
            end
            throws = throws + 1
            local back, before = throws % 2 == 0, pose(mesh)
            if back then flip(mesh) end
            log(string.format("throw %d %s %s simulated=%s parent=%s | %s -> %s", throws, back and "flipped" or "kept", asset(mesh),
                tostring(try(function() return mesh:IsAnySimulatingPhysics() end)),
                name(try(function() return mesh:GetAttachParent() end)), before, pose(mesh)))
            ExecuteInGameThreadWithDelay(1000, function()
                if try(function() return mesh:IsValid() end) then log("  after 1s " .. pose(mesh)) end
            end)
            return "done"
        end)
        if not ok then
            log("error: " .. tostring(result))
        elseif result == "wait" and left > 1 then
            handle(bag, left - 1)
        end
    end)
end

NotifyOnNewObject("/Script/Starbreeze.SBZBagItem", function(bag) handle(bag, TRIES) end)
-- Every heist starts with the front.
pcall(function() RegisterInitGameStatePostHook(function() throws = 0 end) end)
print("[PillowRandomFlip] loaded\n")
