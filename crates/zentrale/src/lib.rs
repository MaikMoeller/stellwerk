//! The Zentrale: stores the configuration, derives each device's desired state, talks to the
//! agents and steers the hub Syncthing.

pub mod activity;
pub mod agents;
pub mod api;
pub mod app;
pub mod audit;
pub mod auth;
pub mod backup;
pub mod browse;
pub mod ca;
pub mod desired;
pub mod discovery;
pub mod disk;
pub mod files;
pub mod folder_locks;
pub mod headers;
pub mod healthcheck;
pub mod hub;
mod hub_folders;
pub mod leftovers;
pub mod live;
pub mod local_time;
pub mod mcp;
pub mod model;
pub mod pairing;
pub mod password_prompt;
pub mod phones;
pub mod presence;
pub mod proton;
pub mod server;
pub mod share_paths;
pub mod store;
pub mod versions;
pub mod waiting;
pub mod web;
pub mod webhook;
pub mod why;
