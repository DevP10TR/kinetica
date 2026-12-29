# maps: {K: V}, values found by a key
keys: map maps dict dictionary hashmap set count counter word words frequency inventory phone contacts lookup group słownik licznik zlicz słowa kontakty
```kin
start
 ages={"Ola":30,"Jan":25}
 counts:{text:int}={} # an empty map needs a type
 each w in "a b a".split(" "):counts[w]=(counts.get(w)??0)+1
 ages["Ewa"]=41 # adds or replaces
 say ages["Ola"] # stops the program if the key is missing
 if let a=ages.get("Jan") # get gives V?
  say a
 each name,age in ages # in the order of insertion
  say "{name}: {age}"
 old=ages.remove("Ola") # V?
 say ages.len,ages.contains("Ola"),old??0
 names=ages.keys # [K]; ages.values() is [V]
 names.sort()
 say names
 groups:{text:[int]}={}
 if not groups.contains("x"):groups["x"]=[]
 groups["x"].push(1)
 ages.clear()
```
Keys: text, int, uint or flag. For a set use `{text: flag}`.
