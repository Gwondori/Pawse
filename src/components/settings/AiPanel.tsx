import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Alert, Badge, Button, Group, Loader, PasswordInput, Popover, Select, Stack, Text, Textarea } from "@mantine/core";

import AiDirection from "./AiDirection";
import type { AiView, Tally } from "../../types/ai";

function errorText(error: unknown): string {
    return typeof error === "string" ? error : String(error);
}

// 요청 횟수와 토큰 수를 한 줄로 적는다. 캐시에서 읽은 입력과 캐시에 쓴 입력은 값이 달라 따로 보인다.
function tallyText(tally: Tally): string {
    const count = (value: number) => value.toLocaleString("ko-KR");
    return `대화 ${count(tally.chats)}번, 계획 ${count(tally.plans)}번 · 입력 ${count(tally.tokens.input)} · 캐시 읽기 ${count(tally.tokens.cacheRead)} · 캐시 쓰기 ${count(tally.tokens.cacheWrite)} · 출력 ${count(tally.tokens.output)} 토큰`;
}

// 설정 창의 AI 탭. 키는 Rust가 OS 키체인에 넣고, 이 화면은 키가 있는지만 안다.
export default function AiPanel() {
    const [view, setView] = useState<AiView | null>(null);
    const [loadError, setLoadError] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    // 지금 하고 있는 일. 그 단추에만 진행 표시를 띄우고 다른 단추는 막는다.
    const [busy, setBusy] = useState<string | null>(null);
    const [key, setKey] = useState("");
    const [editingKey, setEditingKey] = useState(false);
    const [prompt, setPrompt] = useState("");
    const [confirming, setConfirming] = useState<"key" | "memory" | null>(null);
    const refreshed = useRef(false);

    // 커맨드를 부르고 돌아온 내용으로 화면을 바꾼다. 실패하면 이유를 보이고 false를 반환한다.
    const run = useCallback(async (name: string, command: string, args?: Record<string, unknown>) => {
        setBusy(name);
        setError(null);
        try {
            setView(await invoke<AiView>(command, args));
            return true;
        } catch (error) {
            setError(errorText(error));
            return false;
        } finally {
            setBusy(null);
        }
    }, []);

    useEffect(() => {
        invoke<AiView>("get_ai_settings")
            .then((loaded) => {
                setView(loaded);
                setPrompt(loaded.extraPrompt);
            })
            .catch((error) => {
                console.error(`AI 설정을 불러오지 못했다: ${errorText(error)}`);
                setLoadError(errorText(error));
            });
    }, []);

    // 키는 있는데 이번 실행에서 모델 목록을 아직 받지 않았으면 탭을 열 때 한 번 받는다.
    useEffect(() => {
        if (view && view.hasKey && view.models.length === 0 && view.modelsError === null && !refreshed.current) {
            refreshed.current = true;
            void run("models", "refresh_ai_models");
        }
    }, [view, run]);

    if (loadError !== null) {
        return <Alert color="red" title="AI 설정을 불러오지 못했다">{loadError}</Alert>;
    }
    if (view === null) {
        return (
            <Group justify="center" py="xl">
                <Loader size="sm" />
            </Group>
        );
    }

    const provider = view.providers.find((item) => item.id === view.provider);
    const showKeyInput = !view.hasKey || editingKey;
    // 고른 모델이 이번에 받은 목록에 없어도(아직 받지 않았거나 업체가 내렸어도) 고른 그대로 보인다.
    const modelOptions = view.models.map((model) => ({ value: model.id, label: model.name }));
    if (view.model && !view.models.some((model) => model.id === view.model?.id)) {
        modelOptions.unshift({ value: view.model.id, label: view.model.name });
    }

    const saveKey = async (event: React.FormEvent) => {
        event.preventDefault();
        if (await run("key", "set_ai_key", { key })) {
            setKey("");
            setEditingKey(false);
            refreshed.current = true;
        }
    };

    return (
        <Stack gap="lg">
            <Text size="sm" c="dimmed">
                키와 모델을 정하면 펫을 두 번 누르거나 오른쪽 클릭의 “말 걸기”로 말을 걸 수 있다. 답은 펫의 말풍선에 뜬다.
                아래 행동 지휘를 켜면 AI가 펫들의 할 일도 짜 준다.
                업체로 보내는 것은 말투 지시, 화면에 있는 펫의 이름·종·하는 일과 누가 함께 있는지, 지금 시각, 지난 대화,
                그리고 행동 지휘를 켰을 때 방금 있었던 일(펫을 쓰다듬었다, 새 펫이 왔다 등)이다. 화면 내용이나 열린 앱은 보내지 않는다.
            </Text>
            {error !== null && (
                <Alert color="red" withCloseButton onClose={() => setError(null)}>
                    {error}
                </Alert>
            )}

            <Select label="업체" data={view.providers.map((item) => ({ value: item.id, label: item.label }))} value={view.provider} disabled={view.providers.length < 2} allowDeselect={false} description="다른 업체는 뒤에 더한다." />

            <Stack gap="xs">
                <Group gap="xs">
                    <Text size="sm" fw={500}>API 키</Text>
                    <Badge size="sm" variant="light" color={view.hasKey ? "teal" : "gray"}>{view.hasKey ? "키체인에 있음" : "없음"}</Badge>
                </Group>
                <Text size="xs" c="dimmed">
                    키는 설정 파일이 아니라 OS 키체인(macOS 키체인, Windows 자격 증명 관리자)에만 둔다. 업체 콘솔({provider?.consoleUrl})에서 이 앱만 쓸 키를 따로 만들고 사용 한도를 걸어 두기를 권한다.
                </Text>
                {showKeyInput ? (
                    <form onSubmit={saveKey}>
                        <Group gap="xs" align="flex-end">
                            <PasswordInput style={{ flex: 1 }} placeholder="업체 콘솔에서 복사한 키" value={key} onChange={(event) => setKey(event.currentTarget.value)} disabled={busy !== null} autoComplete="off" aria-label="API 키" />
                            <Button type="submit" loading={busy === "key"} disabled={busy !== null || !key.trim()}>확인하고 저장</Button>
                            {view.hasKey && <Button variant="default" disabled={busy !== null} onClick={() => { setEditingKey(false); setKey(""); }}>취소</Button>}
                        </Group>
                    </form>
                ) : (
                    <Group gap="xs">
                        <Button size="xs" variant="light" disabled={busy !== null} onClick={() => setEditingKey(true)}>키 바꾸기</Button>
                        <Popover opened={confirming === "key"} onChange={(opened) => setConfirming(opened ? "key" : null)} position="bottom-start" withArrow>
                            <Popover.Target>
                                <Button size="xs" variant="subtle" color="red" loading={busy === "clear-key"} disabled={busy !== null} onClick={() => setConfirming(confirming === "key" ? null : "key")}>키 지우기</Button>
                            </Popover.Target>
                            <Popover.Dropdown>
                                <Stack gap="xs">
                                    <Text size="sm">키체인에서 키를 지운다. 고른 모델과 지난 대화는 그대로 둔다.</Text>
                                    <Group justify="flex-end" gap="xs">
                                        <Button size="xs" variant="default" onClick={() => setConfirming(null)}>취소</Button>
                                        <Button size="xs" color="red" onClick={() => { setConfirming(null); void run("clear-key", "clear_ai_key"); }}>지우기</Button>
                                    </Group>
                                </Stack>
                            </Popover.Dropdown>
                        </Popover>
                    </Group>
                )}
            </Stack>

            <Stack gap="xs">
                <Group gap="xs" align="flex-end">
                    <Select
                        style={{ flex: 1 }}
                        label="모델"
                        description="이 키로 쓸 수 있는 모델을 업체에게 받아 보여 준다. 모델마다 값이 크게 다르니 업체의 가격표를 보고 고른다."
                        placeholder={view.hasKey ? "모델 고르기" : "키를 먼저 넣는다"}
                        data={modelOptions}
                        value={view.model?.id ?? null}
                        onChange={(id) => { if (id !== null && id !== view.model?.id) { void run("model", "set_ai_model", { id }); } }}
                        disabled={busy !== null || !view.hasKey || view.models.length === 0}
                        allowDeselect={false}
                        searchable
                    />
                    <Button variant="default" loading={busy === "models"} disabled={busy !== null || !view.hasKey} onClick={() => void run("models", "refresh_ai_models")}>목록 새로 받기</Button>
                </Group>
                {view.modelsError !== null && <Alert color="orange" title="모델 목록을 받지 못했다">{view.modelsError}</Alert>}
            </Stack>

            <Stack gap="xs">
                <Textarea
                    label="추가 프롬프트"
                    description={`기본 말투 지시 뒤에 붙여 보낸다. 말투나 호칭, 알아 두었으면 하는 것을 적는다. ${view.maxPromptChars}자까지 쓸 수 있다.`}
                    placeholder="예: 반말로 짧게 대답해 줘."
                    value={prompt}
                    onChange={(event) => setPrompt(event.currentTarget.value)}
                    maxLength={view.maxPromptChars}
                    autosize
                    minRows={3}
                    maxRows={8}
                    disabled={busy !== null}
                />
                <Group justify="flex-end">
                    <Button size="xs" loading={busy === "prompt"} disabled={busy !== null || prompt.trim() === view.extraPrompt} onClick={() => void run("prompt", "set_ai_prompt", { text: prompt })}>프롬프트 저장</Button>
                </Group>
            </Stack>

            <AiDirection view={view} busy={busy !== null} onChange={(direction) => void run("direction", "set_ai_direction", { direction })} />

            <Stack gap="xs">
                <Group justify="space-between">
                    <Text size="sm">기억하는 대화: {view.turnCount}차례</Text>
                    <Popover opened={confirming === "memory"} onChange={(opened) => setConfirming(opened ? "memory" : null)} position="bottom-end" withArrow>
                        <Popover.Target>
                            <Button size="xs" variant="subtle" color="red" loading={busy === "memory"} disabled={busy !== null || (view.turnCount === 0 && view.memoryError === null)} onClick={() => setConfirming(confirming === "memory" ? null : "memory")}>기억 지우기</Button>
                        </Popover.Target>
                        <Popover.Dropdown>
                            <Stack gap="xs">
                                <Text size="sm">지난 대화를 모두 지운다. 되돌릴 수 없다.</Text>
                                <Group justify="flex-end" gap="xs">
                                    <Button size="xs" variant="default" onClick={() => setConfirming(null)}>취소</Button>
                                    <Button size="xs" color="red" onClick={() => { setConfirming(null); void run("memory", "clear_ai_memory"); }}>지우기</Button>
                                </Group>
                            </Stack>
                        </Popover.Dropdown>
                    </Popover>
                </Group>
                <Text size="xs" c="dimmed">펫이 몇 마리든 하나의 대화로 이어 가고, 앱을 다시 켜도 기억한다. 오래된 대화부터 잊는다.</Text>
                {view.memoryError !== null && (
                    <Alert color="red" title="대화 기록을 읽지 못했다">
                        기존 파일을 덮어쓰지 않도록 대화를 저장하지 않는다. 기억을 지우면 새로 시작한다. {view.memoryError}
                    </Alert>
                )}
            </Stack>

            <Stack gap={4}>
                <Group justify="space-between">
                    <Text size="sm" fw={500}>사용량</Text>
                    <Button size="compact-xs" variant="subtle" loading={busy === "usage"} disabled={busy !== null} onClick={() => void run("usage", "get_ai_settings")}>새로 고침</Button>
                </Group>
                {view.usage.since === "" ? (
                    <Text size="sm">아직 보낸 요청이 없다.</Text>
                ) : (
                    <>
                        <Text size="sm">오늘({view.usage.day}): {tallyText(view.usage.today)}</Text>
                        <Text size="sm">{view.usage.since}부터: {tallyText(view.usage.total)}</Text>
                    </>
                )}
                <Text size="xs" c="dimmed">값은 모델마다 달라 토큰 수만 센다. 실제 요금은 업체 콘솔에서 확인한다.</Text>
            </Stack>

            <Stack gap={4}>
                {view.saveError !== null && (
                    <Alert color="red" title="파일에 저장하지 못했다">
                        이번 실행 동안은 유지되지만 다음 실행에는 남지 않는다. {view.saveError}
                    </Alert>
                )}
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>AI 설정 파일: {view.filePath}</Text>
                <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>대화 기록 파일: {view.memoryPath}</Text>
            </Stack>
        </Stack>
    );
}
