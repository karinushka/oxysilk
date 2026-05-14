import os
import sys
import xml.etree.ElementTree as ET

# HID Code to evdev Key Name mapping
HID_MAPPING = {
    "070004": "KEY_A",
    "070005": "KEY_B",
    "070006": "KEY_C",
    "070007": "KEY_D",
    "070008": "KEY_E",
    "070009": "KEY_F",
    "07000A": "KEY_G",
    "07000B": "KEY_H",
    "07000C": "KEY_I",
    "07000D": "KEY_J",
    "07000E": "KEY_K",
    "07000F": "KEY_L",
    "070010": "KEY_M",
    "070011": "KEY_N",
    "070012": "KEY_O",
    "070013": "KEY_P",
    "070014": "KEY_Q",
    "070015": "KEY_R",
    "070016": "KEY_S",
    "070017": "KEY_T",
    "070018": "KEY_U",
    "070019": "KEY_V",
    "07001A": "KEY_W",
    "07001B": "KEY_X",
    "07001C": "KEY_Y",
    "07001D": "KEY_Z",
    "07001E": "KEY_1",
    "07001F": "KEY_2",
    "070020": "KEY_3",
    "070021": "KEY_4",
    "070022": "KEY_5",
    "070023": "KEY_6",
    "070024": "KEY_7",
    "070025": "KEY_8",
    "070026": "KEY_9",
    "070027": "KEY_0",
    "070028": "KEY_ENTER",
    "070029": "KEY_ESC",
    "07002A": "KEY_BACKSPACE",
    "07002B": "KEY_TAB",
    "07002C": "KEY_SPACE",
    "07002D": "KEY_MINUS",
    "07002E": "KEY_EQUAL",
    "07002F": "KEY_LEFTBRACE",
    "070030": "KEY_RIGHTBRACE",
    "070031": "KEY_BACKSLASH",
    "070033": "KEY_SEMICOLON",
    "070034": "KEY_APOSTROPHE",
    "070035": "KEY_GRAVE",
    "070036": "KEY_COMMA",
    "070037": "KEY_DOT",
    "070038": "KEY_SLASH",
    "070039": "KEY_CAPSLOCK",
    "07003A": "KEY_F1",
    "07003B": "KEY_F2",
    "07003C": "KEY_F3",
    "07003D": "KEY_F4",
    "07003E": "KEY_F5",
    "07003F": "KEY_F6",
    "070040": "KEY_F7",
    "070041": "KEY_F8",
    "070042": "KEY_F9",
    "070043": "KEY_F10",
    "070044": "KEY_F11",
    "070045": "KEY_F12",
    "070046": "KEY_SYSRQ",
    "070047": "KEY_SCROLLLOCK",
    "070048": "KEY_PAUSE",
    "070049": "KEY_INSERT",
    "07004A": "KEY_HOME",
    "07004B": "KEY_PAGEUP",
    "07004C": "KEY_DELETE",
    "07004D": "KEY_END",
    "07004E": "KEY_PAGEDOWN",
    "07004F": "KEY_RIGHT",
    "070050": "KEY_LEFT",
    "070051": "KEY_DOWN",
    "070052": "KEY_UP",
    "0700E0": "KEY_LEFTCTRL",
    "0700E1": "KEY_LEFTSHIFT",
    "0700E2": "KEY_LEFTALT",
    "0700E3": "KEY_LEFTMETA",
    "0700E4": "KEY_RIGHTCTRL",
    "0700E5": "KEY_RIGHTSHIFT",
    "0700E6": "KEY_RIGHTALT",
    "0700E7": "KEY_RIGHTMETA",
}

# Orbweaver Dpad mapping
DPAD_MAPPING = {
    "UP": "KEY_UP",
    "DOWN": "KEY_DOWN",
    "LEFT": "KEY_LEFT",
    "RIGHT": "KEY_RIGHT",
    "UL": "KEY_UP", # Simplification
    "UR": "KEY_UP", # Simplification
    "LL": "KEY_DOWN", # Simplification
    "LR": "KEY_DOWN", # Simplification
}

def write_toml(config, file_path):
    with open(file_path, "w") as f:
        f.write("# Converted from Razer Synapse XML Profile\n\n")
        for layer_id, mappings in sorted(config["layers"].items(), key=lambda x: int(x[0])):
            if not mappings:
                continue
            f.write(f"[layers.{layer_id}]\n")
            for k, v in sorted(mappings.items()):
                f.write(f'{k} = "{v}"\n')
            f.write("\n")

def convert_xml_to_toml(xml_path):
    try:
        tree = ET.parse(xml_path)
    except ET.ParseError as e:
        print(f"Error parsing {xml_path}: {e}")
        return

    root = tree.getroot()

    profile_name_elem = root.find(".//ProfileName")
    profile_name = profile_name_elem.text if profile_name_elem is not None else None
    
    if not profile_name:
        profile_name = os.path.splitext(os.path.basename(xml_path))[0]
    
    # Sanitize filename
    toml_filename = "".join([c for c in profile_name if c.isalnum() or c in (' ', '.', '_')]).strip()
    toml_filename = toml_filename.replace(' ', '_') + ".toml"

    config = {"layers": {}}

    keymaps = root.findall(".//Keymap/KeymapItem")
    for keymap in keymaps:
        index_elem = keymap.find("KeymapIndex")
        if index_elem is None:
            continue
        index = int(index_elem.text) - 1 # 0-indexed for TOML
        layer_mappings = {}

        # Keys
        for key in keymap.findall(".//KeyList/Key"):
            physical_hid = key.get("id")
            physical_name = HID_MAPPING.get(physical_hid)
            if not physical_name:
                continue
            
            assignment = key.find("Assignment")
            if assignment is None:
                continue
            
            assign_id = assignment.get("id")
            if assign_id == "SINGLEKEY":
                hid_elem = assignment.find("HID")
                if hid_elem is not None:
                    target_hid = hid_elem.text
                    target_name = HID_MAPPING.get(target_hid)
                    if target_name and (index == 0 or target_name != physical_name):
                        layer_mappings[physical_name] = target_name
            elif assign_id == "KEYMAP":
                target_idx_elem = assignment.find("KeymapIndex")
                if target_idx_elem is not None:
                    target_index = int(target_idx_elem.text) - 1
                    # Only add if it's not a redundant layer switch or we're on layer 0
                    if index == 0 or target_index != index:
                        layer_mappings[physical_name] = f"LAYER_{target_index}"
            elif assign_id == "MACRO":
                uuid_elem = assignment.find('UUID')
                uuid = uuid_elem.text if uuid_elem is not None else "UNKNOWN"
                layer_mappings[physical_name] = f"TODO: MACRO {uuid}"
            elif assign_id == "DEFAULT":
                pass 
            else:
                layer_mappings[physical_name] = f"TODO: {assign_id}"

        # Dpad
        for dpad_list in ["DpadButtonsList", "DpadDirectionalList"]:
            for dpad in keymap.findall(f".//{dpad_list}/Dpad"):
                dpad_id = dpad.get("id")
                physical_name = DPAD_MAPPING.get(dpad_id)
                if not physical_name:
                    continue

                assignment = dpad.find("Assignment")
                if assignment is None:
                    continue

                assign_id = assignment.get("id")
                if assign_id == "SINGLEKEY":
                    hid_elem = assignment.find("HID")
                    if hid_elem is not None:
                        target_hid = hid_elem.text
                        target_name = HID_MAPPING.get(target_hid)
                        if target_name and (index == 0 or target_name != physical_name):
                            layer_mappings[physical_name] = target_name
                elif assign_id == "KEYMAP":
                    target_idx_elem = assignment.find("KeymapIndex")
                    if target_idx_elem is not None:
                        target_index = int(target_idx_elem.text) - 1
                        # Avoid adding redundant layer switches for DPAD in secondary layers
                        if index == 0:
                            layer_mappings[physical_name] = f"LAYER_{target_index}"
                        elif target_index != index:
                            # Check if this is a "real" assignment or just Synapse padding
                            # In secondary layers, Synapse often maps Dpad to self or other layers
                            # We'll skip it if it's the ONLY type of mapping in this layer
                            layer_mappings[physical_name] = f"LAYER_{target_index}"
            
        # Heuristic: If a secondary layer ONLY contains LAYER_X assignments on DPAD keys,
        # it's likely Synapse padding/default state and we skip it.
        if index > 0:
            is_redundant = True
            for k, v in layer_mappings.items():
                if not (k in DPAD_MAPPING.values() and v.startswith("LAYER_")):
                    is_redundant = False
                    break
            if is_redundant:
                layer_mappings = {}

        if layer_mappings or index == 0:
            config["layers"][str(index)] = layer_mappings

    write_toml(config, toml_filename)
    print(f"Converted {xml_path} -> {toml_filename}")

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python3 convert_profiles.py <xml_file1> [xml_file2 ...]")
        sys.exit(1)
    
    for arg in sys.argv[1:]:
        if os.path.isfile(arg):
            convert_xml_to_toml(arg)
        elif os.path.isdir(arg):
            for f in os.listdir(arg):
                if f.endswith(".xml"):
                    convert_xml_to_toml(os.path.join(arg, f))
