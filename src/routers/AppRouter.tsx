import { BrowserRouter, Routes, Route } from "react-router-dom";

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
        <BrowserRouter>
            <Routes>
                {RouteList.map((route) => (
                    <Route key={route.path} path={route.path} element={route.element} />
                ))}
                <Route path="/log-viewer" element={<LogViewer />} />
            </Routes>
        </BrowserRouter>
    );
}
