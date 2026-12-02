#pragma once

#include "device.hpp"

#include <cstdint>
#include <string>
#include <vector>

constexpr uint32_t kDefaultWatchIntervalSeconds = 5;
constexpr uint32_t kMaxWatchIntervalSeconds = 3600;

enum class CliAction {
    Tray,
    DumpHid,
    Snapshots,
};

struct CliOptions {
    bool json = false;
    bool watch = false;
    uint32_t intervalSeconds = kDefaultWatchIntervalSeconds;
    std::wstring device;
};

struct CliParseResult {
    CliAction action = CliAction::Tray;
    CliOptions options;
    std::wstring error;
};

inline bool ParseWatchInterval(const std::wstring& raw, uint32_t& seconds) {
    if (raw.empty()) return false;
    uint32_t value = 0;
    for (const wchar_t ch : raw) {
        if (ch < L'0' || ch > L'9') return false;
        value = value * 10 + static_cast<uint32_t>(ch - L'0');
        if (value > kMaxWatchIntervalSeconds) return false;
    }
    if (value == 0) return false;
    seconds = value;
    return true;
}

inline CliParseResult ParseCliArgs(const std::vector<std::wstring>& args) {
    CliParseResult result;
    auto fail = [&result](const std::wstring& message) {
        result.error = message;
        result.action = CliAction::Tray;
        return result;
    };

    if (args.empty()) return result;
    if (args.size() == 1 && args[0] == L"--dump-hid") {
        result.action = CliAction::DumpHid;
        return result;
    }
    for (const auto& arg : args) {
        if (arg == L"--dump-hid") {
            return fail(L"--dump-hid cannot be combined with other arguments.");
        }
    }

    bool deviceSeen = false;
    for (size_t index = 0; index < args.size(); ++index) {
        const std::wstring& arg = args[index];
        if (arg == L"--json") {
            if (result.options.json) return fail(L"--json was specified more than once.");
            result.options.json = true;
        } else if (arg == L"--watch") {
            if (result.options.watch) return fail(L"--watch was specified more than once.");
            result.options.watch = true;
            if (index + 1 < args.size() && args[index + 1].rfind(L"--", 0) != 0) {
                if (!ParseWatchInterval(args[++index], result.options.intervalSeconds)) {
                    return fail(L"Watch interval must be an integer from 1 to 3600 seconds.");
                }
            }
        } else if (arg == L"--device") {
            if (deviceSeen) return fail(L"--device was specified more than once.");
            deviceSeen = true;
            if (++index >= args.size()) return fail(L"--device requires a nonempty filter.");
            result.options.device = Trim(args[index]);
            if (result.options.device.empty() || result.options.device.rfind(L"--", 0) == 0) {
                return fail(L"--device requires a nonempty filter.");
            }
        } else {
            return fail(L"Unknown argument: " + arg);
        }
    }

    if (deviceSeen && !result.options.json && !result.options.watch) {
        return fail(L"--device requires --json or --watch.");
    }
    if (!result.options.json && !result.options.watch) {
        return fail(L"Expected --json, --watch, or --dump-hid.");
    }
    result.action = CliAction::Snapshots;
    return result;
}
