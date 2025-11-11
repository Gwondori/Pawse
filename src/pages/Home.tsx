import { MantineProvider } from '@mantine/core';

import '@mantine/core/styles.css';
import "../styles/App.css";

function Home() {
    return (
        <MantineProvider defaultColorScheme='auto'>
        </MantineProvider>
    );
}

export default Home;
