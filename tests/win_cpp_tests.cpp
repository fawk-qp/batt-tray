#include "alert_tracker.hpp"
#include "cli.hpp"
#include "device.hpp"
#include "tray.hpp"
#include "vendor_hid.hpp"

#include <array>
#include <cassert>
#include <cwchar>
#include <string>
#include <vector>

static void TestAlertTracker() {
    AlertTracker t;

    assert(t.Evaluate(0, L"Mouse", 15, false, 100) == AlertLevel::Low15);
    assert(t.Evaluate(0, L"Mouse", 14, false, 110) == AlertLevel::None);
    assert(t.Evaluate(0, L"Mouse", 15, false, 120) == AlertLevel::None);
    assert(t.Evaluate(0, L"Mouse", 14, false, 130) == AlertLevel::None);

    // Jump from Low15 to <= 5 triggers Critical5 once
    assert(t.Evaluate(0, L"Mouse", 5, false, 140) == AlertLevel::Critical5);
    assert(t.Evaluate(0, L"Mouse", 4, false, 150) == AlertLevel::None);

    // Direct <= 5 without prior Low15 emits only Critical5
    assert(t.Evaluate(1, L"Keyboard", 4, false, 160) == AlertLevel::Critical5);
    assert(t.Evaluate(1, L"Keyboard", 10, false, 170) == AlertLevel::None);

    // Reset at >= 20%
    assert(t.Evaluate(0, L"Mouse", 20, false, 180) == AlertLevel::None);
    assert(t.Evaluate(0, L"Mouse", 15, false, 190) == AlertLevel::Low15);

    // Reset on charging
    assert(t.Evaluate(0, L"Mouse", 12, true, 200) == AlertLevel::None);
    assert(t.Evaluate(0, L"Mouse", 12, false, 210) == AlertLevel::Low15);

    // Offline reset after 1800 seconds
    t.PruneOffline(210 + 1800);
    assert(t.Evaluate(0, L"Mouse", 14, false, 2020) == AlertLevel::Low15);

    // Eviction when exceeding 32 entries (oldest by lastSeenSec is evicted)
    AlertTracker cap;
    for (int i = 0; i < 33; ++i) {
        assert(cap.Evaluate(0, L"Dev" + std::to_wstring(i), 14, false, static_cast<uint64_t>(1000 + i)) == AlertLevel::Low15);
    }
    // Dev0 was evicted, so it triggers again; Dev1 remains tracked
    assert(cap.Evaluate(0, L"Dev1", 14, false, 2000) == AlertLevel::None);
    assert(cap.Evaluate(0, L"Dev0", 14, false, 2001) == AlertLevel::Low15);
}

static void TestSanitizeDeviceText() {
    const std::wstring dirty = L"\u061CMouse\u202E \u200BLogitech\uFEFF MX";
    assert(SanitizeDeviceText(dirty) == L"Mouse Logitech MX");

    const std::wstring cyr = L"Мышь Keychron K2";
    assert(SanitizeDeviceText(cyr) == L"Мышь Keychron K2");
}

static void TestComputeSlotVisibility() {
    const bool allOff[3] = {false, false, false};
    const bool oneOn[3] = {true, false, false};

    auto v1 = ComputeSlotVisibility(allOff, false, 2);
    assert(v1.visible[0] && v1.visible[1] && v1.visible[2]);
    assert(!v1.anchorMode);

    auto v2 = ComputeSlotVisibility(oneOn, true, 2);
    assert(v2.visible[0] && !v2.visible[1] && !v2.visible[2]);
    assert(!v2.anchorMode);

    auto v3 = ComputeSlotVisibility(allOff, true, 2);
    assert(!v3.visible[0] && !v3.visible[1] && v3.visible[2]);
    assert(v3.anchorMode);
    assert(v3.anchorSlot == 2);

    auto v4 = ComputeSlotVisibility(allOff, true, 1);
    assert(!v4.visible[0] && v4.visible[1] && !v4.visible[2]);
    assert(v4.anchorMode);
    assert(v4.anchorSlot == 1);
}

static void TestCompx20Parser() {
    const auto req = BuildCompx20BatteryRequest();
    uint32_t reqSum = 0;
    for (size_t i = 0; i < 19; ++i) reqSum += req[i];
    assert((reqSum & 0xFFu) == 0x5Eu);
    assert(req[19] == 0x5Eu);

    std::array<uint8_t, 20> rx{};
    rx[0] = 0x13;
    rx[1] = 0x4A;
    rx[2] = 0x01;
    rx[4] = 0x02;
    rx[5] = 0x60;
    rx[6] = 0x01;
    rx[19] = 0xC1;

    int pct = -1;
    bool charging = true;
    assert(ParseCompx20BatteryResponse(rx.data(), rx.size(), pct, charging));
    assert(pct == 96);
    assert(!charging);

    auto badCrc = rx;
    badCrc[19] ^= 0x01u;
    assert(!ParseCompx20BatteryResponse(badCrc.data(), badCrc.size(), pct, charging));

    auto badPct = rx;
    badPct[5] = 101;
    uint32_t s = 0;
    for (size_t i = 0; i < 19; ++i) s += badPct[i];
    badPct[19] = static_cast<uint8_t>(s & 0xFFu);
    assert(!ParseCompx20BatteryResponse(badPct.data(), badPct.size(), pct, charging));

    assert(!ParseCompx20BatteryResponse(rx.data(), 19, pct, charging));
}

static void TestCustomDevicesTsvParser() {
    const std::string tsv =
        "\xEF\xBB\xBF# header comment\r\n"
        "\r\n"
        "  # indented comment\n"
        "3554\tFA09\tcompx20\tkeyboard\t-\tAula F75\r\n"
        "0x1532\t0x00C0\trazer91\tmouse\t0x1F\tRazer Viper V3 Pro\n"
        "046D\tC548\thidpp\t-\treceiver\tLogitech Bolt\n"
        "3554\tFA09\tbadproto\tkeyboard\t-\tBad Proto\n"
        "3554\tFA09\tcompx20\tspeaker\t-\tBad Slot\n"
        "3554\tFA09\tcompx20\tkeyboard\t-\tExtra\tField\n"
        "3554\tFA09\tcompx20\tkeyboard\t134A\tBad Param\n"
        "3554\tFA09\tcompx20\tkeyboard\n";

    const auto specs = ParseCustomDevicesTsv(tsv);
    assert(specs.size() == 3);

    assert(specs[0].vid == 0x3554);
    assert(specs[0].pid == 0xFA09);
    assert(specs[0].protocol == CustomProtocol::Compx20);
    assert(specs[0].slot == DeviceKind::Keyboard);
    assert(specs[0].name == L"Aula F75");

    assert(specs[1].vid == 0x1532);
    assert(specs[1].pid == 0x00C0);
    assert(specs[1].protocol == CustomProtocol::Razer91);
    assert(specs[1].slot == DeviceKind::Mouse);
    assert(specs[1].hasRazerTxId && specs[1].razerTxId == 0x1Fu);

    assert(specs[2].vid == 0x046D);
    assert(specs[2].pid == 0xC548);
    assert(specs[2].protocol == CustomProtocol::Hidpp);
    assert(specs[2].slot == DeviceKind::Unknown);
    assert(specs[2].hidppReceiver == 1);
}

static std::array<DeviceState, 3> DemoStates() {
    std::array<DeviceState, 3> states{};
    states[0].name = L"Razer Viper";
    states[0].percent = 87;
    states[0].online = true;
    states[0].charging = false;
    states[2].name = L"AirPods 🎧";
    states[2].percent = 55;
    states[2].online = true;
    states[2].charging = true;
    return states;
}

static void TestJsonFormattingAndFiltering() {
    const auto states = DemoStates();
    assert(ToUtf8(L"").empty());
    assert(ToUtf8(L"Мышь 🎧") == "\xD0\x9C\xD1\x8B\xD1\x88\xD1\x8C \xF0\x9F\x8E\xA7");

    const std::string json = FormatJson(states);
    const std::string expected =
        "{\"devices\":["
        "{\"slot\":\"mouse\",\"name\":\"Razer Viper\",\"percent\":87,\"online\":true,\"charging\":false},"
        "{\"slot\":\"keyboard\",\"name\":\"\",\"percent\":null,\"online\":false,\"charging\":false},"
        "{\"slot\":\"headphones\",\"name\":\"AirPods 🎧\",\"percent\":55,\"online\":true,\"charging\":true}"
        "]}";
    assert(json == expected);

    assert(FormatJson(states, L"VIPER").find("Razer Viper") != std::string::npos);
    assert(FormatJson(states, L"KEYBOARD").find("\"slot\":\"keyboard\"") != std::string::npos);
    assert(FormatJson(states, L"pods").find("AirPods") != std::string::npos);
    assert(FormatJson(states, L"missing") == "{\"devices\":[]}");

    auto edgeStates = states;
    edgeStates[1].online = false;
    edgeStates[1].percent = 42;
    edgeStates[2].name.clear();
    edgeStates[2].percent = -1;
    edgeStates[2].charging = false;
    const std::string edgeJson = FormatJson(edgeStates, L"keyboard");
    assert(edgeJson == "{\"devices\":[{\"slot\":\"keyboard\",\"name\":\"\",\"percent\":null,\"online\":false,\"charging\":false}]}");
    const std::string unknownPctJson = FormatJson(edgeStates, L"headphones");
    assert(unknownPctJson == "{\"devices\":[{\"slot\":\"headphones\",\"name\":\"\",\"percent\":null,\"online\":true,\"charging\":false}]}");
    assert(FormatText(edgeStates, L"headphones") == L"headphones: Headphones | unknown battery | online | discharging");

    const std::wstring text = FormatText(states);
    assert(text.find(L"mouse: Razer Viper | 87% | online | discharging") != std::wstring::npos);
    assert(text.find(L"keyboard: offline") != std::wstring::npos);
    assert(text.find(L"headphones: AirPods 🎧 | 55% | online | charging") != std::wstring::npos);
    assert(FormatText(states, L"missing") == L"No devices match the filter.");
}

static void TestJsonEscapingAndPrivacy() {
    std::array<DeviceState, 3> states{};
    states[0].name = L"quote\" backslash\\ newline\n tab\t ctrl\x1";
    states[0].percent = 80;
    states[0].online = true;
    states[0].items.push_back(DeviceEntry{
        L"private-key", L"private-name", L"private-container", 0xAABBCCDDEEFF,
        80, false, false, true
    });

    const std::string json = FormatJson(states);
    assert(json.find("quote\\\"") != std::string::npos);
    assert(json.find("backslash\\\\") != std::string::npos);
    assert(json.find("newline\\n") != std::string::npos);
    assert(json.find("tab\\t") != std::string::npos);
    assert(json.find("ctrl\\u0001") != std::string::npos);
    assert(json.find("private-key") == std::string::npos);
    assert(json.find("private-name") == std::string::npos);
    assert(json.find("private-container") == std::string::npos);
    assert(json.find("AABBCCDDEEFF") == std::string::npos);
    assert(FormatJson(states, L"private-key") == "{\"devices\":[]}");
    assert(FormatJson(states, L"private-name") == "{\"devices\":[]}");
    assert(FormatJson(states, L"private-container") == "{\"devices\":[]}");
    assert(FormatText(states, L"private-container") == L"No devices match the filter.");
}

static void TestCliParser() {
    auto result = ParseCliArgs({});
    assert(result.action == CliAction::Tray);
    assert(result.error.empty());

    result = ParseCliArgs({L"--dump-hid"});
    assert(result.action == CliAction::DumpHid);
    assert(result.error.empty());

    result = ParseCliArgs({L"--json"});
    assert(result.action == CliAction::Snapshots);
    assert(result.options.json && !result.options.watch);
    assert(result.options.intervalSeconds == 5);

    result = ParseCliArgs({L"--watch", L"--json", L"--device", L"  MoUsE  "});
    assert(result.action == CliAction::Snapshots);
    assert(result.options.json && result.options.watch);
    assert(result.options.intervalSeconds == 5);
    assert(result.options.device == L"MoUsE");

    for (const wchar_t* value : {L"1", L"60", L"3600"}) {
        result = ParseCliArgs({L"--watch", value});
        assert(result.action == CliAction::Snapshots);
        assert(result.options.watch && !result.options.json);
        assert(result.options.intervalSeconds == static_cast<uint32_t>(std::wcstoul(value, nullptr, 10)));
    }

    const std::array<std::vector<std::wstring>, 18> invalid{{
        {L"--watch", L"0"},
        {L"--watch", L"3601"},
        {L"--watch", L"-1"},
        {L"--watch", L"1.5"},
        {L"--watch", L"abc"},
        {L"--watch", L""},
        {L"--device"},
        {L"--device", L""},
        {L"--device", L"   "},
        {L"--device", L"--json"},
        {L"--device", L"mouse"},
        {L"--json", L"--json"},
        {L"--watch", L"--watch"},
        {L"--json", L"--dump-hid"},
        {L"--interval", L"2"},
        {L"positional"},
        {L"--unknown"},
        {L"--watch", L"999999999999999999999"},
    }};
    for (const auto& args : invalid) {
        result = ParseCliArgs(args);
        assert(!result.error.empty());
    }
}

int main() {
    TestAlertTracker();
    TestSanitizeDeviceText();
    TestComputeSlotVisibility();
    TestCompx20Parser();
    TestCustomDevicesTsvParser();
    TestJsonFormattingAndFiltering();
    TestJsonEscapingAndPrivacy();
    TestCliParser();
    return 0;
}
