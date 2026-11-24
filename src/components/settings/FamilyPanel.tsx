import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Alert, Badge, Button, Group, Loader, Modal, Paper, Stack, Text } from "@mantine/core";

import PetNameInput from "./PetNameInput";
import { SPECIES_LABELS, type FamilyMemberView, type FamilyView } from "../../types/family";

const REFRESH_MS = 2000;

export default function FamilyPanel() {
    const [view, setView] = useState<FamilyView | null>(null);
    const [loadError, setLoadError] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [editing, setEditing] = useState<FamilyMemberView | null>(null);
    const [forgetting, setForgetting] = useState<FamilyMemberView | null>(null);
    const [name, setName] = useState("");
    const [busy, setBusy] = useState(false);
    const requestRef = useRef(0);

    const refresh = useCallback(async () => {
        const request = ++requestRef.current;
        try {
            const next = await invoke<FamilyView>("get_family");
            if (request === requestRef.current) {
                setView(next);
                setLoadError(null);
            }
        } catch (error) {
            if (request === requestRef.current) {
                setLoadError(String(error));
            }
        }
    }, []);

    useEffect(() => {
        void refresh();
        // 입력창을 여는 동안에도 펫이 오간다. 편집 중인 글은 건드리지 않고 목록의 상태만 갱신한다.
        const timer = window.setInterval(() => { void refresh(); }, REFRESH_MS);
        window.addEventListener("focus", refresh);
        return () => {
            ++requestRef.current;
            window.clearInterval(timer);
            window.removeEventListener("focus", refresh);
        };
    }, [refresh]);

    const change = async (command: "rename_family" | "forget_family", member: FamilyMemberView) => {
        if (busy) {
            return;
        }
        setBusy(true);
        setError(null);
        ++requestRef.current;
        try {
            await invoke(command, { id: member.id, ...(command === "rename_family" ? { name } : {}) });
            setEditing(null);
            setForgetting(null);
            await refresh();
        } catch (error) {
            setError(String(error));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Stack gap="md">
            <Text size="sm" c="dimmed">이름을 지어 준 펫만 식구로 기억한다. 외출한 식구는 가끔 저절로 놀러 오고(기본 탭의 "식구가 찾아올 확률"), 트레이의 데려오기에서 이름을 골라 부를 수도 있다.</Text>
            {loadError && <Alert color="red">{loadError}</Alert>}
            {error && !editing && !forgetting && <Alert color="red">{error}</Alert>}
            {!view && !loadError && <Loader size="sm" />}
            {view?.loadError && <Alert color="red" title="식구 목록을 읽지 못했다">기존 파일을 덮어쓰지 않도록 이름을 저장하지 않는다. {view.loadError}</Alert>}
            {view && !view.loadError && view.members.length === 0 && <Text size="sm">아직 기억하는 식구가 없다. 펫을 오른쪽 클릭해 이름을 지어 주면 식구가 된다.</Text>}
            {view?.members.map((member) => (
                <Paper key={member.id} withBorder p="sm" radius="md">
                    <Group justify="space-between" wrap="wrap">
                        <Stack gap={4} style={{ minWidth: 0, flex: 1 }}>
                            <Text fw={600} style={{ overflowWrap: "anywhere" }}>{member.name}</Text>
                            <Group gap="xs">
                                <Text size="xs" c="dimmed">{SPECIES_LABELS[member.species]}</Text>
                                <Badge size="xs" variant="light" color={member.departing ? "orange" : member.present ? "teal" : "gray"}>
                                    {member.departing ? "돌아가는 중" : member.present ? "함께 있음" : "외출 중"}
                                </Badge>
                            </Group>
                        </Stack>
                        <Group gap="xs">
                            <Button size="xs" variant="light" disabled={busy || !!view.loadError} onClick={() => { setError(null); setName(member.name); setEditing(member); }}>이름 바꾸기</Button>
                            <Button size="xs" variant="subtle" color="red" disabled={busy || !!view.loadError} onClick={() => { setError(null); setForgetting(member); }}>지우기</Button>
                        </Group>
                    </Group>
                </Paper>
            ))}
            {view && <Text size="xs" c="dimmed" style={{ overflowWrap: "anywhere" }}>식구 파일: {view.filePath}</Text>}
            <Modal opened={editing !== null} onClose={() => { if (!busy) { setEditing(null); setError(null); } }} title="이름 바꾸기" centered closeOnEscape={!busy} closeOnClickOutside={!busy}>
                <form onSubmit={(event) => { event.preventDefault(); if (editing) { void change("rename_family", editing); } }}>
                    <Stack gap="md">
                        <PetNameInput maxChars={view?.maxNameChars ?? 0} value={name} onChange={(event) => setName(event.currentTarget.value)} data-autofocus disabled={busy} />
                        {error && <Alert color="red">{error}</Alert>}
                        <Group justify="flex-end"><Button type="submit" loading={busy} disabled={!name.trim()}>저장</Button></Group>
                    </Stack>
                </form>
            </Modal>
            <Modal opened={forgetting !== null} onClose={() => { if (!busy) { setForgetting(null); setError(null); } }} title="식구 기억 지우기" centered closeOnEscape={!busy} closeOnClickOutside={!busy}>
                <Stack gap="md">
                    <Text size="sm">{forgetting?.name}의 이름과 기억을 지운다. 지금 화면에 있으면 그대로 남지만 이름 없는 손님이 되고, 돌아간 뒤에는 다시 찾아오지 않는다.</Text>
                    {error && <Alert color="red">{error}</Alert>}
                    <Group justify="flex-end"><Button color="red" loading={busy} onClick={() => { if (forgetting) { void change("forget_family", forgetting); } }}>기억 지우기</Button></Group>
                </Stack>
            </Modal>
        </Stack>
    );
}
