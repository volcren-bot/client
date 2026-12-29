# Cs2

## Cs2.script

Definition:
```luau
function Cs2.script(bytes: string): Script?
```
A compiled CS2 script's instructions (`{ op, value }`) and switch tables, from the bytes of a file of cache index 12. Nil when the bytes aren't a script, including when the instruction count doesn't match the file's own count.

Example:
```luau
local Cs2 = require("@volcren/cs2")
local Host = require("@volcren/host")

local bytes = Host.cache_file(12, 4024, 0)
local script = bytes and Cs2.script(bytes)
print(script and #script.instructions)
```

## Cs2.first_switch

Definition:
```luau
function Cs2.first_switch(s: Script): (number?, { [number]: number }?)
```
The position of the script's first switch instruction and its table, mapping each case value to the jump from the instruction after it. Nil when the script has no switch or its table is missing.

Example:
```luau
local Cs2 = require("@volcren/cs2")
local Host = require("@volcren/host")

local bytes = Host.cache_file(12, 4024, 0)
local script = bytes and Cs2.script(bytes)
if script then
	local at, cases = Cs2.first_switch(script)
	print(at, cases and next(cases))
end
```

## Cs2.dbrow

Definition:
```luau
function Cs2.dbrow(bytes: string): { [number]: Column }?
```
A database row's columns by number, each as `{ types, values }` (values are a list of tuples), from the bytes of a file of cache index 2, archive 38. Nil when the bytes aren't a row.

Example:
```luau
local Cs2 = require("@volcren/cs2")
local Host = require("@volcren/host")

local bytes = Host.cache_file(2, 38, 17)
local row = bytes and Cs2.dbrow(bytes)
print(row and row[2].values[1][1])
```

## Cs2.dbindex

Definition:
```luau
function Cs2.dbindex(bytes: string): { [number | string]: { number } }?
```
A database table's rows by the value they hold in one column, from the bytes of a file of cache index 21, whose archive is the table and whose file is the column plus one. Only the columns the game looks rows up by have such a file. File 0 lists every row under the value 0. Nil when the bytes aren't an index.

Example:
```luau
local Cs2 = require("@volcren/cs2")
local Host = require("@volcren/host")

local bytes = Host.cache_file(21, 113, 1)
local rows = bytes and Cs2.dbindex(bytes)
print(rows and rows[31] and rows[31][1])
```
