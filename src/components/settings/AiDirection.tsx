import { useEffect, useState } from "react";
import { Alert, NumberInput, Stack, Switch, Text } from "@mantine/core";

import type { AiView, Direction } from "../../types/ai";

// 간격이 요청 횟수로 얼마쯤인지 보여 줄 때 기준으로 삼는 하루 사용 시간.
const EXAMPLE_HOURS = 8;

interface NumberSettingProps {
    label: string;
    description: string;
    value: number;
    range: [number, number];
    unit: string;
    disabled: boolean;
    onCommit: (value: number) => void;
}

// 입력을 마치고 칸을 벗어나거나 Enter를 누르면 값을 보낸다. 입력하는 동안에는 보내지 않는다(값마다 설정 파일을 쓰게 된다).
// 범위를 벗어난 값이나 빈칸은 보내지 않고 전 값으로 되돌린다.
function NumberSetting({ label, description, value, range, unit, disabled, onCommit }: NumberSettingProps) {
    const [input, setInput] = useState<number | string>(value);

    useEffect(() => {
        setInput(value);
    }, [value]);

    const commit = () => {
        if (typeof input !== "number" || !Number.isInteger(input) || input < range[0] || input > range[1]) {
            setInput(value);
            return;
        }
        if (input !== value) {
            onCommit(input);
        }
    };

    return (
        <NumberInput
            label={label}
            description={`${description} ${range[0]}~${range[1]}${unit} 사이로 정한다.`}
            value={input}
            onChange={setInput}
            onBlur={commit}
            onKeyDown={(event) => {
                if (event.key === "Enter") {
                    commit();
                }
            }}
            min={range[0]}
            max={range[1]}
            clampBehavior="none"
            allowDecimal={false}
            allowNegative={false}
            suffix={` ${unit}`}
            disabled={disabled}
        />
    );
}

interface AiDirectionProps {
    view: AiView;
    busy: boolean;
    /** 바꾼 설정 전체를 보낸다. */
    onChange: (direction: Direction) => void;
}

// 설정 창 AI 탭의 행동 지휘 묶음. AI가 펫들의 할 일을 짜 주는 기능과, 펫이 먼저 말을 건네는 기능을 켜고 끈다.
export default function AiDirection({ view, busy, onChange }: AiDirectionProps) {
    const { enabled, intervalSeconds, dailyLimit, speakFirst, speakGapMinutes } = view.direction;
    const settings: Direction = { enabled, intervalSeconds, dailyLimit, speakFirst, speakGapMinutes };
    // 키와 모델이 없거나 고른 모델로는 계획을 받을 수 없으면 켤 수 없다. 켜 둔 것을 끄는 것은 언제나 된다.
    const blocked = !view.ready || view.direction.unavailable !== null;
    const perDay = Math.round((EXAMPLE_HOURS * 3600) / intervalSeconds);
    const idleMinutes = Math.round(view.direction.idleSeconds / 60);

    return (
        <Stack gap="sm">
            <Text size="sm" fw={500}>행동 지휘</Text>
            {/* 설명을 Switch의 description에 넣으면 스위치의 이름(화면 낭독기가 읽는 이름)에 설명 전체가 붙는다. 따로 둔다. */}
            <Stack gap={4}>
                <Switch label="AI가 펫들의 할 일을 짠다" checked={enabled} disabled={busy || (blocked && !enabled)} onChange={(event) => onChange({ ...settings, enabled: event.currentTarget.checked })} />
                <Text size="xs" c="dimmed">
                    켜 두면 {intervalSeconds}초마다 업체에 요청을 보내 펫들이 한동안 할 일(걷기, 쉬기, 서로 다가가기 등)을 받아 온다. 요청마다 업체 요금이 든다.
                    받지 못하면 전처럼 무작위로 움직인다. 커서가 {idleMinutes}분 넘게 멈춰 있으면 자리에 없는 것으로 보고 받지 않는다.
                </Text>
                {!view.ready && <Text size="xs" c="dimmed">키와 모델을 먼저 정해야 켤 수 있다.</Text>}
            </Stack>
            {view.direction.unavailable !== null && <Alert color="orange" title="이 모델로는 쓸 수 없다">{view.direction.unavailable}</Alert>}
            {view.direction.halted !== null && (
                <Alert color="red" title="계획 받기를 멈췄다">
                    {view.direction.halted} 아래 설정이나 키, 모델을 바꾸면 다시 해 본다.
                </Alert>
            )}
            <NumberSetting
                label="계획을 받는 간격"
                description={`이 간격이면 ${EXAMPLE_HOURS}시간에 약 ${perDay}번 받는다. 펫을 쓰다듬거나 새 펫이 오면 간격을 기다리지 않고 한 번 더 받는다.`}
                value={intervalSeconds}
                range={view.direction.intervalRange}
                unit="초"
                disabled={busy}
                onCommit={(value) => onChange({ ...settings, intervalSeconds: value })}
            />
            <NumberSetting
                label="하루 상한"
                description={`오늘 ${view.usage.today.plans}번 받았다. 상한에 닿으면 그날은 더 받지 않고 무작위로 움직인다.`}
                value={dailyLimit}
                range={view.direction.dailyLimitRange}
                unit="번"
                disabled={busy}
                onCommit={(value) => onChange({ ...settings, dailyLimit: value })}
            />
            <Stack gap={4}>
                <Switch label="펫이 먼저 말을 건넨다" checked={speakFirst} disabled={busy} onChange={(event) => onChange({ ...settings, speakFirst: event.currentTarget.checked })} />
                <Text size="xs" c="dimmed">
                    계획에 든 한두 마디를 말풍선으로 띄운다. 건넨 말은 대화에 기억되어, 이어서 말을 걸면 펫이 무엇에 대한 대꾸인지 안다. 행동 지휘가 켜져 있을 때만 쓰인다.
                </Text>
            </Stack>
            <NumberSetting
                label="먼저 말을 건네는 간격"
                description="한 번 말을 건넨 뒤 이만큼은 다시 건네지 않는다."
                value={speakGapMinutes}
                range={view.direction.speakGapRange}
                unit="분"
                disabled={busy || !speakFirst}
                onCommit={(value) => onChange({ ...settings, speakGapMinutes: value })}
            />
        </Stack>
    );
}
