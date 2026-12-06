import { BrowserRouter, Routes, Route } from "react-router-dom";
import { MantineProvider } from "@mantine/core";

import "@mantine/core/styles.css";
import "../styles/App.css";
import "../styles/Overlay.css";
import "../styles/Chat.css";

import Home from "../pages/Home";
import LogViewer from "../pages/LogViewer";
import Overlay from "../pages/Overlay";
import PetChat from "../pages/PetChat";
import PetName from "../pages/PetName";
import Settings from "../pages/Settings";

// src-tauri habitat::adapter::overlay_window::OVERLAY_ROUTE 와 일치해야 한다.
export const OVERLAY_PATH = "/overlay";
// src-tauri settings::controller::window::SETTINGS_ROUTE 와 일치해야 한다.
export const SETTINGS_PATH = "/settings";
// src-tauri settings::controller::family::PET_NAME_ROUTE 와 일치해야 한다.
export const PET_NAME_PATH = "/pet-name";
// src-tauri ai::controller::window::CHAT_ROUTE 와 일치해야 한다.
export const PET_CHAT_PATH = "/pet-chat";

interface RouteConfig {
    path: string;
    name: string;
    element: React.ReactNode;
}

export const RouteList: RouteConfig[] = [
    {
        path: "/",
        name: "Home",
        element: <Home />,
    }
];

export default function AppRouter() {
    return (
        <MantineProvider defaultColorScheme="auto">
            <BrowserRouter>
                <Routes>
                    {RouteList.map((route) => (
                        <Route key={route.path} path={route.path} element={route.element} />
                    ))}
                    <Route path="/log-viewer" element={<LogViewer />} />
                    <Route path={OVERLAY_PATH} element={<Overlay />} />
                    <Route path={SETTINGS_PATH} element={<Settings />} />
                    <Route path={PET_NAME_PATH} element={<PetName />} />
                    <Route path={PET_CHAT_PATH} element={<PetChat />} />
                </Routes>
            </BrowserRouter>
        </MantineProvider>
    );
}
