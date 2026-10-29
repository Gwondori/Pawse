import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import {
    Badge,
    Button,
    Collapse,
    Divider,
    Flex,
    Group,
    Highlight,
    Menu,
    ScrollArea,
    Select,
    Stack,
    Text,
    TextInput,
    Title,
} from "@mantine/core";

interface LogEntry {
    id: number;
    level: string;
    message: string;
    timestamp: string;
    source: string;
}

const LEVEL_COLORS: Record<string, string> = {
    debug: "gray",
    info: "blue",
    warn: "yellow",
    error: "red",
};

// Time, level and source columns are left out of a drag selection, so copying
// several rows gives only the messages, one per line.
const NO_SELECT: CSSProperties = { userSelect: "none", WebkitUserSelect: "none" };

// How long the export result stays next to the title.
const EXPORT_NOTE_MS = 4000;

// The two things the Export menu saves (src-tauri logger::ExportScope).
type ExportScope = "visible" | "file";

interface ExportNote {
    ok: boolean;
    text: string;
}

let autoCounter = 0;

function testLog(level: string, message: string) {
    invoke("relay_log", { level, message, source: "frontend" }).catch(() => {});
}

// One exported line, in the same shape as the log file: [time LEVEL source] message.
function exportLine(e: LogEntry): string {
    return `[${e.timestamp} ${e.level.toUpperCase().padEnd(5)} ${e.source}] ${e.message}`;
}

// The file name part of a saved path (Windows or POSIX separators).
function fileName(path: string): string {
    return path.split(/[\\/]/).pop() ?? path;
}

function LogViewerContent() {
    const [entries, setEntries] = useState<LogEntry[]>([]);
    const [filter, setFilter] = useState<string | null>("all");
    const [autoScroll, setAutoScroll] = useState(true);
    const viewport = useRef<HTMLDivElement>(null);
    const autoIntervalRef = useRef<ReturnType<typeof setInterval> | null>(null);
    const [autoRunning, setAutoRunning] = useState(false);
    const [autoCount, setAutoCount] = useState(0);
    const [showTest, setShowTest] = useState(false);
    const [search, setSearch] = useState("");
    const [caseSensitive, setCaseSensitive] = useState(false);
    const [exporting, setExporting] = useState(false);
    const [exportNote, setExportNote] = useState<ExportNote | null>(null);
    const exportNoteTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
        // Load buffered history first.
        invoke<LogEntry[]>("get_log_buffer").then(setEntries);

        // Append new entries, deduplicating by id to handle the fetch/listen race.
        const promise = listen<LogEntry>("log-entry", (event) => {
            setEntries((prev) => {
                if (prev.some((e) => e.id === event.payload.id)) return prev;
                return [...prev, event.payload];
            });
        });
        return () => {
            promise.then((unlisten) => unlisten());
            if (autoIntervalRef.current) clearInterval(autoIntervalRef.current);
            if (exportNoteTimer.current) clearTimeout(exportNoteTimer.current);
        };
    }, []);

    useEffect(() => {
        if (!autoScroll) return;
        viewport.current?.scrollTo({ top: viewport.current.scrollHeight });
    }, [entries, autoScroll]);

    const MAX_RENDERED = 500;
    const query = search.trim();
    // Every entry that passes the level filter and search. Only the last
    // MAX_RENDERED are drawn, but "visible" export saves all of them.
    const matched = entries.filter((e) => {
        const levelOk = filter === "all" || !filter || e.level === filter;
        if (!query) return levelOk;
        const [msg, src] = caseSensitive
            ? [e.message, e.source]
            : [e.message.toLowerCase(), e.source.toLowerCase()];
        const q = caseSensitive ? query : query.toLowerCase();
        return levelOk && (msg.includes(q) || src.includes(q));
    });
    const filtered = matched.slice(-MAX_RENDERED);

    const showExportNote = (note: ExportNote) => {
        setExportNote(note);
        if (exportNoteTimer.current) clearTimeout(exportNoteTimer.current);
        exportNoteTimer.current = setTimeout(() => setExportNote(null), EXPORT_NOTE_MS);
    };

    // The save dialog opens in the backend. A cancelled dialog resolves to null.
    const exportLogs = (scope: ExportScope) => {
        setExporting(true);
        const lines = scope === "visible" ? matched.map(exportLine) : [];
        invoke<string | null>("export_logs", { scope, lines })
            .then((path) => {
                if (path) showExportNote({ ok: true, text: `저장함: ${fileName(path)}` });
            })
            .catch((e) => showExportNote({ ok: false, text: `저장 실패: ${String(e)}` }))
            .finally(() => setExporting(false));
    };

    const startAutoLog = () => {
        if (autoIntervalRef.current) return;
        setAutoRunning(true);
        autoIntervalRef.current = setInterval(() => {
            autoCounter += 1;
            const levels = ["info", "info", "warn", "error", "debug"] as const;
            const level = levels[autoCounter % levels.length];
            testLog(level, `[auto #${autoCounter}] 자동 로그 테스트 — ${new Date().toISOString()}`);
            setAutoCount(autoCounter);
        }, 800);
    };

    const stopAutoLog = () => {
        if (autoIntervalRef.current) {
            clearInterval(autoIntervalRef.current);
            autoIntervalRef.current = null;
        }
        setAutoRunning(false);
    };

    return (
        <Stack h="100vh" p="md" gap="sm" style={{ boxSizing: "border-box" }}>
            {/* Header */}
            <Group justify="space-between" align="center">
                <Group gap="xs">
                    <Title order={4}>Log Viewer</Title>
                    {exportNote && (
                        <Text size="xs" c={exportNote.ok ? "teal" : "red"}>
                            {exportNote.text}
                        </Text>
                    )}
                </Group>
                <Group gap="xs" style={{ flex: 1 }} justify="flex-end">
                <TextInput
                        size="xs"
                        placeholder="검색..."
                        value={search}
                        onChange={(e) => setSearch(e.currentTarget.value)}
                        onKeyDown={(e) => e.key === "Escape" && setSearch("")}
                        w={200}
                        rightSection={
                            <Button
                                size="compact-xs"
                                variant={caseSensitive ? "filled" : "subtle"}
                                color="gray"
                                onClick={() => setCaseSensitive((v) => !v)}
                                title="대소문자 구분"
                                style={{ fontFamily: "monospace", fontWeight: 700 }}
                            >
                                Aa
                            </Button>
                        }
                        rightSectionWidth={36}
                    />
                    <Select
                        size="xs"
                        value={filter}
                        onChange={setFilter}
                        data={[
                            { value: "all", label: "All" },
                            { value: "debug", label: "Debug" },
                            { value: "info", label: "Info" },
                            { value: "warn", label: "Warn" },
                            { value: "error", label: "Error" },
                        ]}
                        w={90}
                    />
                    <Button
                        size="xs"
                        variant={autoScroll ? "filled" : "outline"}
                        onClick={() => setAutoScroll((v) => !v)}
                    >
                        Auto-scroll
                    </Button>
                    <Menu position="bottom-end" withinPortal={false}>
                        <Menu.Target>
                            <Button size="xs" variant="outline" loading={exporting}>
                                Export ▾
                            </Button>
                        </Menu.Target>
                        <Menu.Dropdown>
                            <Menu.Item disabled={matched.length === 0} onClick={() => exportLogs("visible")}>
                                보이는 로그 ({matched.length}줄)
                            </Menu.Item>
                            <Menu.Item onClick={() => exportLogs("file")}>로그 파일 전체</Menu.Item>
                        </Menu.Dropdown>
                    </Menu>
                    <Button
                        size="xs"
                        variant="subtle"
                        color="red"
                        onClick={() => setEntries([])}
                    >
                        Clear
                    </Button>
                    <Button
                        size="xs"
                        variant={showTest ? "light" : "subtle"}
                        onClick={() => setShowTest((v) => !v)}
                    >
                        Test {showTest ? "▲" : "▼"}
                    </Button>
                </Group>
            </Group>

            {/* Log list */}
            <Flex flex={1} direction="column" style={{ minHeight: 0 }}>
                <ScrollArea flex={1} viewportRef={viewport}>
                    <Stack gap={2}>
                        {filtered.length === 0 && (
                            <Text size="sm" c="dimmed" ta="center" mt="xl">
                                No log entries yet
                            </Text>
                        )}
                        {filtered.map((entry) => (
                            <Group key={entry.id} gap="xs" wrap="nowrap" align="flex-start">
                                <Text
                                    size="xs"
                                    c="dimmed"
                                    ff="monospace"
                                    style={{ whiteSpace: "nowrap", flexShrink: 0, ...NO_SELECT }}
                                >
                                    {(() => {
                                        const d = new Date(entry.timestamp);
                                        const t = d.toLocaleTimeString([], {
                                            hour: "2-digit",
                                            minute: "2-digit",
                                            second: "2-digit",
                                        });
                                        const ms = d.getMilliseconds().toString().padStart(3, "0");
                                        return `${t}.${ms}`;
                                    })()}
                                </Text>
                                <Badge
                                    size="xs"
                                    color={LEVEL_COLORS[entry.level] ?? "gray"}
                                    style={{ flexShrink: 0, ...NO_SELECT }}
                                >
                                    {entry.level.toUpperCase()}
                                </Badge>
                                <Badge
                                    size="xs"
                                    variant="outline"
                                    color="gray"
                                    style={{ flexShrink: 0, ...NO_SELECT }}
                                >
                                    {entry.source}
                                </Badge>
                                <Highlight
                                    size="xs"
                                    ff="monospace"
                                    style={{ wordBreak: "break-all" }}
                                    highlight={query}
                                    highlightStyles={{ backgroundColor: "#ffe066", borderRadius: 2 }}
                                >
                                    {entry.message}
                                </Highlight>
                            </Group>
                        ))}
                    </Stack>
                </ScrollArea>
            </Flex>

            {/* Test footer — hidden by default */}
            <Collapse in={showTest}>
                <Divider label="Test" labelPosition="left" mb="xs" />
                <Stack gap="xs">
                    <Group gap="xs">
                        <Text size="xs" c="dimmed" w={60}>Frontend</Text>
                        <Button size="xs" onClick={() => testLog("info", "log 테스트")}>log</Button>
                        <Button size="xs" color="blue" onClick={() => testLog("info", "info 테스트")}>info</Button>
                        <Button size="xs" color="yellow" onClick={() => testLog("warn", "warn 테스트")}>warn</Button>
                        <Button size="xs" color="red" onClick={() => testLog("error", "error 테스트")}>error</Button>
                        <Button size="xs" color="gray" onClick={() => testLog("debug", "debug 테스트")}>debug</Button>
                        <Button
                            size="xs"
                            variant="outline"
                            onClick={() => testLog("info", JSON.stringify({ key: "value", num: 42, arr: [1, 2, 3] }))}
                        >
                            객체
                        </Button>
                    </Group>
                    <Group gap="xs">
                        <Text size="xs" c="dimmed" w={60}>Rust</Text>
                        <Button
                            size="xs"
                            variant="outline"
                            color="orange"
                            onClick={() => invoke("test_rust_log").catch(() => {})}
                        >
                            debug / info / warn / error
                        </Button>
                    </Group>
                    <Group gap="xs">
                        <Text size="xs" c="dimmed" w={60}>Auto</Text>
                        <Button
                            size="xs"
                            variant="filled"
                            color="teal"
                            onClick={startAutoLog}
                            disabled={autoRunning}
                        >
                            시작 (0.8s)
                        </Button>
                        <Button
                            size="xs"
                            variant="filled"
                            color="orange"
                            onClick={stopAutoLog}
                            disabled={!autoRunning}
                        >
                            중지
                        </Button>
                        {autoCount > 0 && (
                            <Text size="xs" c="dimmed">{autoCount}개 전송됨</Text>
                        )}
                    </Group>
                </Stack>
            </Collapse>
        </Stack>
    );
}

export default LogViewerContent;
