-- Run from the repository root. Read one complete build, including files
-- that span many lines. Native Windows shells use python and have no
-- PYTHONPATH=... prefix for setting a variable on one command.
return function(kind)
    assert(kind == "rivals" or kind == "levers")
    local python = package.config:sub(1, 1) == "\\" and "python" or "python3"
    local pipe = assert(io.popen(python .. " -B tools/mod_test_payload.py " .. kind))
    local files = {}
    while true do
        local header = assert(pipe:read("*l"), "incomplete mod test build")
        if header == "done" then break end
        local size, name = header:match("^(%d+) (.+)$")
        size = assert(tonumber(size), "invalid mod test header")
        local text = size == 0 and "" or pipe:read(size)
        assert(text and #text == size and not files[name], "invalid mod test file: " .. name)
        files[name] = text
    end
    pipe:close()
    return files
end
