#!/usr/bin/env node
import { main } from "../lib/run.js";

await main(process.argv.slice(2));
