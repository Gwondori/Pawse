import { BrowserRouter, Routes, Route } from "react-router-dom";
import { MantineProvider } from "@mantine/core";

import "@mantine/core/styles.css";
import "../styles/App.css";

import Home from "../pages/Home";
import LogViewer from "../pages/LogViewer";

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
                </Routes>
            </BrowserRouter>
        </MantineProvider>
    );
}
