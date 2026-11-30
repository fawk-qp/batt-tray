#include "alert_tracker.hpp"
#include "device.hpp"
#include "tray.hpp"
#include "vendor_hid.hpp"

#include <array>
#include <cassert>
#include <string>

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

int main() {
    TestAlertTracker();
    TestSanitizeDeviceText();
    TestComputeSlotVisibility();
    TestCompx20Parser();
    TestCustomDevicesTsvParser();
    return 0;
}
