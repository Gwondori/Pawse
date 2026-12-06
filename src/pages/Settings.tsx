import { useCallback, useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { Accordion, Alert, Badge, Button, Container, Group, Loader, Popover, Stack, Switch, Tabs, Text } from "@mantine/core";

import AiPanel from "../components/settings/AiPanel";
import FamilyPanel from "../components/settings/FamilyPanel";
import FieldInput from "../components/settings/FieldInput";
import { isChanged } from "../lib/settings/fieldFormat";
import type { GroupView, SettingsView } from "../types/settings";

// 기본 탭에 보이는 묶음. 나머지는 고급 탭에 보인다.
const START_GROUP = "start";
// 탭 이름. 창을 열 때 주소의 tab 값으로 먼저 보일 탭을 고를 수 있다. "ai"는 src-tauri ai::controller::window::SETTINGS_AI_TAB 와 일치해야 한다.
const TABS = ["basic", "advanced", "family", "ai"];

function errorText(error: unknown): string {
    return typeof error === "string" ? error : String(error);
}

function changedCount(group: GroupView): number {
    return group.fields.filter((field) => !field.locked && isChanged(field)).length;
}

export default function Settings() {
    const [params] = useSearchParams();
    const requestedTab = params.get("tab") ?? "";
    const firstTab = TABS.includes(requestedTab) ? requestedTab : TABS[0];
    const [view, setView] = useState<SettingsView | null>(null);
    const [loadError, setLoadError] = useState<string | null>(null);
    const [autostartBusy, setAutostartBusy] = useState(false);
    const [autostartError, setAutostartError] = useState<string | null>(null);
    const [confirmingReset, setConfirmingReset] = useState(false);
    const [resetError, setResetError] = useState<string | null>(null);

    useEffect(() => {
        invoke<SettingsView>("get_settings")
            .then(setView)
            .catch((error) => {
                console.error(`설정을 불러오지 못했다: ${errorText(error)}`);
                setLoadError(errorText(error));
            });
    }, []);

    const update = useCallback(async (key: string, value: number) => {
        try {
            setView(await invoke<SettingsView>("update_setting", { key, value }));
            return null;
        } catch (error) {
            return errorText(error);
        }
    }, []);

    const reset = useCallback(async (keys: string[]) => {
        try {
            setView(await invoke<SettingsView>("reset_settings", { keys }));
            return null;
        } catch (error) {
            return errorText(error);
        }
    }, []);

    const toggleAutostart = async (enabled: boolean) => {
        setAutostartBusy(true);
        try {
            setView(await invoke<SettingsView>("set_autostart", { enabled }));
            setAutostartError(null);
        } catch (error) {
            setAutostartError(errorText(error));
        } finally {
            setAutostartBusy(false);
        }
    };

    if (loadError !== null) {
        return (
            <Container size="sm" py="md">
                <Alert color="red" title="설정을 불러오지 못했다">
                    {loadError}
                </Alert>
            </Container>
        );
    }
    if (view === null) {
        return (
            <Group justify="center" py="xl">
                <Loader size="sm" />
            </Group>
        );
    }

    const startGroup = view.groups.find((group) => group.id === START_GROUP);
    const advancedGroups = view.groups.filter((group) => group.id !== START_GROUP);
    const advancedKeys = advancedGroups.flatMap((group) => group.fields.filter((field) => !field.locked).map((field) => field.key));
    const anyAdvancedChanged = advancedGroups.some((group) => changedCount(group) > 0);

    const resetAdvanced = async () => {
        setConfirmingReset(false);
        setResetError(await reset(advancedKeys));
    };

    return (
        <Container size="sm" py="md">
            <Tabs defaultValue={firstTab}>
                <Tabs.List>
                    <Tabs.Tab value="basic">기본</Tabs.Tab>
                    <Tabs.Tab value="advanced">고급</Tabs.Tab>
                    <Tabs.Tab value="family">식구 목록</Tabs.Tab>
                    <Tabs.Tab value="ai">AI</Tabs.Tab>
                </Tabs.List>

                <Tabs.Panel value="basic" pt="md">
                    <Stack gap="lg">
                        <Stack gap={4}>
                            <Switch
                                label="로그인할 때 자동으로 실행"
                                description="macOS는 로그인 항목(LaunchAgent)에, Windows는 시작 프로그램에 등록한다."
                                checked={view.autostart.enabled}
                                disabled={autostartBusy}
                                onChange={(event) => toggleAutostart(event.currentTarget.checked)}
                                error={autostartError ?? view.autostart.error ?? undefined}
                            />
                            {view.autostart.devBuild && (
                                <Text size="xs" c="orange">
                                    개발 실행 중이다. 지금 켜면 개발용 실행 파일이 등록되므로 확인한 뒤 다시 끈다.
                                </Text>
                            )}
                        </Stack>
                        {startGroup?.fields.map((field) => (
                            <FieldInput key={field.key} field={field} onUpdate={update} onReset={reset} />
                        ))}
                    </Stack>
                </Tabs.Panel>

                <Tabs.Panel value="advanced" pt="md">
                    <Stack gap="md">
                        <Text size="sm" c="dimmed">
                            바꾸면 바로 펫에게 적용되고 저장된다. 하던 행동은 끝까지 이어가고 다음 행동부터 새 값을 쓴다.
                        </Text>
                        <Group justify="flex-end">
                            <Popover opened={confirmingReset} onChange={setConfirmingReset} position="bottom-end" withArrow>
                                <Popover.Target>
                                    <Button size="xs" variant="light" color="gray" disabled={!anyAdvancedChanged} onClick={() => setConfirmingReset((opened) => !opened)}>
                                        고급 값 모두 기본값으로
                                    </Button>
                                </Popover.Target>
                                <Popover.Dropdown>
                                    <Stack gap="xs">
                                        <Text size="sm">고급 탭에서 바꾼 값을 모두 기본값으로 되돌린다.</Text>
                                        <Group justify="flex-end" gap="xs">
                                            <Button size="xs" variant="default" onClick={() => setConfirmingReset(false)}>
                                                취소
                                            </Button>
                                            <Button size="xs" color="red" onClick={resetAdvanced}>
                                                되돌리기
                                            </Button>
                                        </Group>
                                    </Stack>
                                </Popover.Dropdown>
                            </Popover>
                        </Group>
                        {resetError !== null && (
                            <Alert color="red" withCloseButton onClose={() => setResetError(null)}>
                                {resetError}
                            </Alert>
                        )}
                        <Accordion multiple variant="separated">
                            {advancedGroups.map((group) => {
                                const changed = changedCount(group);
                                return (
                                    <Accordion.Item key={group.id} value={group.id}>
                                        <Accordion.Control>
                                            <Group gap="xs">
                                                <span>{group.label}</span>
                                                {changed > 0 && (
                                                    <Badge size="sm" variant="light">
                                                        {changed}개 바꿈
                                                    </Badge>
                                                )}
                                            </Group>
                                        </Accordion.Control>
                                        <Accordion.Panel>
                                            <Stack gap="lg">
                                                {group.fields.map((field) => (
                                                    <FieldInput key={field.key} field={field} onUpdate={update} onReset={reset} />
                                                ))}
                                            </Stack>
                                        </Accordion.Panel>
                                    </Accordion.Item>
                                );
                            })}
                        </Accordion>
                    </Stack>
                </Tabs.Panel>
                <Tabs.Panel value="family" pt="md" keepMounted={false}>
                    <FamilyPanel />
                </Tabs.Panel>
                <Tabs.Panel value="ai" pt="md" keepMounted={false}>
                    <AiPanel />
                </Tabs.Panel>
            </Tabs>

            <Stack gap="xs" mt="xl">
                {view.saveError !== null && (
                    <Alert color="red" title="설정 파일을 저장하지 못했다">
                        값은 적용됐지만 다음 실행에는 남지 않는다. {view.saveError}
                    </Alert>
                )}
                <Text size="xs" c="dimmed" style={{ wordBreak: "break-all" }}>
                    설정 파일: {view.filePath}
                </Text>
            </Stack>
        </Container>
    );
}
