import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Alert, Button, Container, Group, Loader, Stack, Text } from "@mantine/core";

import PetNameInput from "../components/settings/PetNameInput";
import { SPECIES_LABELS, type PetNameView } from "../types/family";

export default function PetName() {
    const [params] = useSearchParams();
    const id = Number(params.get("id"));
    const [pet, setPet] = useState<PetNameView | null>(null);
    const [name, setName] = useState("");
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        let active = true;
        invoke<PetNameView>("get_pet_name", { id }).then((view) => {
            if (active) {
                setPet(view);
                setName(view.name ?? "");
            }
        }).catch((error) => {
            if (active) {
                setError(String(error));
            }
        });
        return () => { active = false; };
    }, [id]);

    const close = () => getCurrentWindow().close().catch((error) => setError(String(error)));
    const submit = async (event: React.FormEvent) => {
        event.preventDefault();
        if (!pet || busy) {
            return;
        }
        setBusy(true);
        setError(null);
        try {
            // 입력창을 연 뒤 돌아가더라도, 기억하는 식구는 이름을 바꿀 수 있다.
            await invoke(pet.familyId === null ? "name_pet" : "rename_family", { id: pet.familyId ?? id, name });
            await close();
        } catch (error) {
            setError(String(error));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Container p="md">
            <form onSubmit={submit}>
                <Stack gap="md">
                    <Text size="sm" c="dimmed">
                        {pet ? `${SPECIES_LABELS[pet.species]}에게 이름을 지어 주면 식구로 기억한다. 돌아간 뒤에도 같은 모습으로 다시 찾아온다.` : "펫을 확인하는 중이다."}
                    </Text>
                    {!pet && !error && <Loader size="sm" />}
                    {pet && <PetNameInput maxChars={pet.maxNameChars} value={name} onChange={(event) => setName(event.currentTarget.value)} autoFocus disabled={busy} />}
                    {error && <Alert color="red">{error}</Alert>}
                    <Group justify="flex-end">
                        <Button variant="default" onClick={close} disabled={busy}>취소</Button>
                        <Button type="submit" loading={busy} disabled={!pet || !name.trim()}>저장</Button>
                    </Group>
                </Stack>
            </form>
        </Container>
    );
}
