--!strict
local Cs2 = {}

export type Instruction = { op: number, value: number | string }

export type Script = {
	instructions: { Instruction },
	tables: { { [number]: number } },
}

Cs2.PUSH_INT = 0
Cs2.GET_VARP = 1
Cs2.RETURN = 21
Cs2.GET_VARBIT = 25
Cs2.GOSUB = 40
Cs2.SWITCH = 60
Cs2.DB_GETFIELD = 7502

local function read_script(bytes: string): Script?
	local n = #bytes
	if n < 20 then
		return nil
	end
	local tables_size = string.unpack(">I2", bytes, n - 1) :: number
	local header = n - 2 - tables_size - 16
	if header < 1 then
		return nil
	end
	local count = string.unpack(">i4", bytes, header + 1) :: number
	local p = header + 1 + 4 + 12
	local table_count = string.byte(bytes, p)
	p += 1
	local tables: { { [number]: number } } = {}
	for _ = 1, table_count do
		local size = string.unpack(">I2", bytes, p) :: number
		p += 2
		local t: { [number]: number } = {}
		for _ = 1, size do
			local key, jump = string.unpack(">i4i4", bytes, p)
			p += 8
			t[key :: number] = jump :: number
		end
		table.insert(tables, t)
	end
	local q = string.find(bytes, "\0", 1, true)
	if q == nil then
		return nil
	end
	q += 1
	local instructions: { Instruction } = {}
	while q <= header do
		local op = string.unpack(">I2", bytes, q) :: number
		q += 2
		local value: number | string
		if op == 3 then
			local e = string.find(bytes, "\0", q, true)
			if e == nil then
				return nil
			end
			value = string.sub(bytes, q, e - 1)
			q = e + 1
		elseif op == 21 or op == 38 or op == 39 or op == 62 or op == 63 then
			value = string.byte(bytes, q)
			q += 1
		elseif op == 61 then
			value = 0
			q += 8
		elseif op <= 100 then
			value = string.unpack(">i4", bytes, q) :: number
			q += 4
		else
			value = string.byte(bytes, q)
			q += 1
		end
		table.insert(instructions, { op = op, value = value })
	end
	if #instructions ~= count then
		return nil
	end
	return { instructions = instructions, tables = tables }
end

function Cs2.script(bytes: string): Script?
	local ok, result = pcall(read_script, bytes)
	return if ok then result else nil
end

function Cs2.first_switch(s: Script): (number?, { [number]: number }?)
	for i, x in ipairs(s.instructions) do
		if x.op == Cs2.SWITCH then
			local t = s.tables[(x.value :: number) + 1]
			if t == nil then
				return nil, nil
			end
			return i, t
		end
	end
	return nil, nil
end

export type Column = { types: { number }, values: { { number | string } } }

Cs2.STRING_TYPE = 36

local function read_dbrow(bytes: string): { [number]: Column }?
	local columns: { [number]: Column } = {}
	local p = 1
	while true do
		local op = string.byte(bytes, p)
		if op == nil then
			return nil
		end
		p += 1
		if op == 0 then
			return columns
		elseif op == 4 then
			while string.byte(bytes, p) >= 128 do
				p += 1
			end
			p += 1
		elseif op == 3 then
			p += 1
			while true do
				local c = string.byte(bytes, p)
				if c == nil then
					return nil
				end
				p += 1
				if c == 255 then
					break
				end
				local type_count = string.byte(bytes, p)
				p += 1
				local types: { number } = {}
				for i = 1, type_count do
					types[i] = string.byte(bytes, p)
					p += 1
				end
				local tuples = string.byte(bytes, p)
				p += 1
				local values: { { number | string } } = {}
				for t = 1, tuples do
					local tuple: { number | string } = {}
					for i = 1, type_count do
						if types[i] == Cs2.STRING_TYPE then
							local e = string.find(bytes, "\0", p, true)
							if e == nil then
								return nil
							end
							tuple[i] = string.sub(bytes, p, e - 1)
							p = e + 1
						else
							tuple[i] = string.unpack(">i4", bytes, p) :: number
							p += 4
						end
					end
					values[t] = tuple
				end
				columns[c] = { types = types, values = values }
			end
		else
			return nil
		end
	end
end

function Cs2.dbrow(bytes: string): { [number]: Column }?
	local ok, result = pcall(read_dbrow, bytes)
	return if ok then result else nil
end

local function read_dbindex(bytes: string): { [number | string]: { number } }?
	local p = 1
	local function varint(): number
		local value, shift = 0, 0
		while true do
			local b = string.byte(bytes, p)
			p += 1
			value += bit32.lshift(bit32.band(b, 127), shift)
			shift += 7
			if b < 128 then
				return value
			end
		end
	end
	if varint() < 1 then
		return nil
	end
	local kind = string.byte(bytes, p)
	p += 1
	local rows: { [number | string]: { number } } = {}
	for _ = 1, varint() do
		local value: number | string
		if kind == 0 then
			value = string.unpack(">i4", bytes, p) :: number
			p += 4
		elseif kind == 1 then
			value = string.unpack(">i8", bytes, p) :: number
			p += 8
		else
			local e = string.find(bytes, "\0", p, true) or error("a string has no end")
			value = string.sub(bytes, p, e - 1)
			p = e + 1
		end
		local found: { number } = {}
		for i = 1, varint() do
			found[i] = varint()
		end
		rows[value] = found
	end
	return rows
end

function Cs2.dbindex(bytes: string): { [number | string]: { number } }?
	local ok, result = pcall(read_dbindex, bytes)
	return if ok then result else nil
end

return Cs2
