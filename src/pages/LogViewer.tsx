import { useEffect, useRef, useState } from "react";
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
    MantineProvider,
    ScrollArea,
    Select,
    Stack,
    Text,
    TextInput,
    Title,
} from "@mantine/core";
import "@mantine/core/styles.css";
import "../styles/App.css";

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

let autoCounter = 0;

function testLog(level: string, message: string) {
    invoke("relay_log", { level, message, source: "frontend" }).catch(() => {});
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
        };
    }, []);

    useEffect(() => {
        if (!autoScroll) return;
        viewport.current?.scrollTo({ top: viewport.current.scrollHeight });
    }, [entries, autoScroll]);

    const MAX_RENDERED = 500;
    const query = search.trim();
    const filtered = entries
        .filter((e) => {
            const levelOk = filter === "all" || !filter || e.level === filter;
            if (!query) return levelOk;
            const [msg, src] = caseSensitive
                ? [e.message, e.source]
                : [e.message.toLowerCase(), e.source.toLowerCase()];
            const q = caseSensitive ? query : query.toLowerCase();
            return levelOk && (msg.includes(q) || src.includes(q));
        })
        .slice(-MAX_RENDERED);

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
                <Title order={4}>Log Viewer</Title>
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
                                    style={{ whiteSpace: "nowrap", flexShrink: 0 }}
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
                                    style={{ flexShrink: 0 }}
                                >
                                    {entry.level.toUpperCase()}
                                </Badge>
                                <Badge
                                    size="xs"
                                    variant="outline"
                                    color="gray"
                                    style={{ flexShrink: 0 }}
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

export default function LogViewer() {
    return (
        <MantineProvider defaultColorScheme="auto">
            <LogViewerContent />
        </MantineProvider>
    );
}
