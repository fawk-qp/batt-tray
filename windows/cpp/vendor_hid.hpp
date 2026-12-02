#pragma once

#include "device.hpp"

#include <array>
#include <cstdint>
#include <cstdlib>
#include <string>
#include <vector>

enum class CustomProtocol : uint8_t {
    Hidpp = 0,
    Razer91 = 1,
    Compx17 = 2,
    Compx20 = 3,
};

struct CustomDeviceSpec {
    uint16_t vid = 0;
    uint16_t pid = 0;
    CustomProtocol protocol = CustomProtocol::Compx17;
    DeviceKind slot = DeviceKind::Unknown;
    bool hasRazerTxId = false;
    uint8_t razerTxId = 0;
    int hidppReceiver = -1;
    std::wstring name;
};

namespace vendor_hid_detail {

inline std::string AsciiTrim(const std::string& s) {
    size_t start = 0;
    while (start < s.size() && (s[start] == ' ' || s[start] == '\t' || s[start] == '\r' || s[start] == '\n')) {
        ++start;
    }
    size_t end = s.size();
    while (end > start && (s[end - 1] == ' ' || s[end - 1] == '\t' || s[end - 1] == '\r' || s[end - 1] == '\n')) {
        --end;
    }
    return s.substr(start, end - start);
}

inline std::string AsciiLower(std::string s) {
    for (char& c : s) {
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
    }
    return s;
}

inline bool IsAsciiHex(char c) {
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
}

inline bool ParseHexU16(const std::string& raw, uint16_t& out) {
    std::string s = AsciiTrim(raw);
    if (s.size() >= 2 && s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) {
        s.erase(0, 2);
    }
    if (s.empty() || s.size() > 4) return false;
    for (char c : s) {
        if (!IsAsciiHex(c)) return false;
    }
    const unsigned long val = std::strtoul(s.c_str(), nullptr, 16);
    if (val == 0 || val > 0xFFFFul) return false;
    out = static_cast<uint16_t>(val);
    return true;
}

inline bool ParseHexU8NonZero(const std::string& raw, uint8_t& out) {
    std::string s = AsciiTrim(raw);
    if (s.size() >= 2 && s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) {
        s.erase(0, 2);
    }
    if (s.empty() || s.size() > 2) return false;
    for (char c : s) {
        if (!IsAsciiHex(c)) return false;
    }
    const unsigned long val = std::strtoul(s.c_str(), nullptr, 16);
    if (val == 0 || val > 0xFFul) return false;
    out = static_cast<uint8_t>(val);
    return true;
}

inline bool Utf8ToWideStrict(const std::string& s, std::wstring& out) {
    if (s.empty()) {
        out.clear();
        return true;
    }
    const int need = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s.data(), static_cast<int>(s.size()), nullptr, 0);
    if (need <= 0) return false;
    out.assign(static_cast<size_t>(need), L'\0');
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s.data(), static_cast<int>(s.size()), out.data(), need);
    return true;
}

} // namespace vendor_hid_detail

inline std::array<uint8_t, 17> BuildCompxBatteryRequest() {
    std::array<uint8_t, 17> tx{};
    tx[0] = 0x08;
    tx[1] = 0x04;
    tx[16] = 0x49;
    return tx;
}

inline bool ParseCompxBatteryResponse(const uint8_t* resp, size_t len, int& outPct, bool& outCharging) {
    if (!resp || len < 17 || resp[0] != 0x08 || resp[1] != 0x04) return false;
    uint32_t sum = 0;
    for (size_t i = 0; i < 17; ++i) sum += resp[i];
    if ((sum & 0xFFu) != 0x55u || resp[6] > 100) return false;
    outPct = static_cast<int>(resp[6]);
    outCharging = (resp[7] != 0 && outPct < 100);
    return true;
}

inline std::array<uint8_t, 20> BuildCompx20BatteryRequest() {
    std::array<uint8_t, 20> tx{};
    tx[0] = 0x13;
    tx[1] = 0x4A;
    tx[2] = 0x01;
    tx[19] = 0x5E;
    return tx;
}

inline bool ParseCompx20BatteryResponse(const uint8_t* resp, size_t len, int& outPct, bool& outCharging) {
    if (!resp || len < 20 || resp[0] != 0x13 || resp[1] != 0x4A || resp[2] != 0x01) return false;
    uint32_t sum = 0;
    for (size_t i = 0; i < 19; ++i) sum += resp[i];
    if ((sum & 0xFFu) != resp[19] || resp[5] > 100) return false;
    outPct = static_cast<int>(resp[5]);
    outCharging = false;
    return true;
}

inline std::vector<CustomDeviceSpec> ParseCustomDevicesTsv(const std::string& rawInput) {
    std::vector<CustomDeviceSpec> out;
    size_t pos = 0;
    if (rawInput.size() >= 3 &&
        static_cast<unsigned char>(rawInput[0]) == 0xEF &&
        static_cast<unsigned char>(rawInput[1]) == 0xBB &&
        static_cast<unsigned char>(rawInput[2]) == 0xBF) {
        pos = 3;
    }

    std::wstring dummyCheck;
    if (pos < rawInput.size() && !vendor_hid_detail::Utf8ToWideStrict(rawInput.substr(pos), dummyCheck)) {
        return out;
    }

    while (pos < rawInput.size() && out.size() < 64) {
        const size_t nl = rawInput.find('\n', pos);
        std::string line = rawInput.substr(pos, nl == std::string::npos ? std::string::npos : nl - pos);
        pos = (nl == std::string::npos) ? rawInput.size() : nl + 1;
        if (!line.empty() && line.back() == '\r') line.pop_back();

        const std::string trimmed = vendor_hid_detail::AsciiTrim(line);
        if (trimmed.empty() || trimmed[0] == '#') continue;

        std::vector<std::string> cols;
        size_t cpos = 0;
        for (;;) {
            const size_t tab = line.find('\t', cpos);
            if (tab == std::string::npos) {
                cols.push_back(line.substr(cpos));
                break;
            }
            cols.push_back(line.substr(cpos, tab - cpos));
            cpos = tab + 1;
        }
        if (cols.size() != 6) continue;

        uint16_t vid = 0;
        uint16_t pid = 0;
        if (!vendor_hid_detail::ParseHexU16(cols[0], vid) ||
            !vendor_hid_detail::ParseHexU16(cols[1], pid)) {
            continue;
        }

        const std::string protoStr = vendor_hid_detail::AsciiLower(vendor_hid_detail::AsciiTrim(cols[2]));
        CustomProtocol proto{};
        if (protoStr == "hidpp") proto = CustomProtocol::Hidpp;
        else if (protoStr == "razer91") proto = CustomProtocol::Razer91;
        else if (protoStr == "compx17") proto = CustomProtocol::Compx17;
        else if (protoStr == "compx20") proto = CustomProtocol::Compx20;
        else continue;

        const std::string slotStr = vendor_hid_detail::AsciiLower(vendor_hid_detail::AsciiTrim(cols[3]));
        DeviceKind slot = DeviceKind::Unknown;
        if (slotStr == "mouse") slot = DeviceKind::Mouse;
        else if (slotStr == "keyboard") slot = DeviceKind::Keyboard;
        else if (slotStr == "headset") slot = DeviceKind::Headphones;
        else if (slotStr != "" && slotStr != "-") continue;

        const std::string paramStr = vendor_hid_detail::AsciiLower(vendor_hid_detail::AsciiTrim(cols[4]));
        bool hasRazerTxId = false;
        uint8_t razerTxId = 0;
        int hidppReceiver = -1;
        if (!paramStr.empty() && paramStr != "-" && paramStr != "auto") {
            if (proto == CustomProtocol::Razer91) {
                if (!vendor_hid_detail::ParseHexU8NonZero(paramStr, razerTxId)) continue;
                hasRazerTxId = true;
            } else if (proto == CustomProtocol::Hidpp) {
                if (paramStr == "receiver" || paramStr == "1") hidppReceiver = 1;
                else if (paramStr == "direct" || paramStr == "0") hidppReceiver = 0;
                else continue;
            } else {
                continue;
            }
        }

        std::wstring nameWide;
        if (!vendor_hid_detail::Utf8ToWideStrict(cols[5], nameWide)) continue;
        std::wstring cleanName = SanitizeDeviceText(nameWide, 64);
        if (cleanName == L"-") cleanName.clear();

        CustomDeviceSpec spec{};
        spec.vid = vid;
        spec.pid = pid;
        spec.protocol = proto;
        spec.slot = slot;
        spec.hasRazerTxId = hasRazerTxId;
        spec.razerTxId = razerTxId;
        spec.hidppReceiver = hidppReceiver;
        spec.name = std::move(cleanName);

        bool updated = false;
        for (auto& existing : out) {
            if (existing.vid == vid && existing.pid == pid) {
                existing = spec;
                updated = true;
                break;
            }
        }
        if (!updated) out.push_back(std::move(spec));
    }
    return out;
}

void ScanVendorHidDevices(std::array<DeviceState, 3>& out);
void DumpHidDevices();
void ResetVendorHidNegativeCache();
void WriteCliStdout(const std::string& text);
