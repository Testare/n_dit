mod executor;
pub mod tutorial;

use std::marker::PhantomData;

use bevy::ecs::system::{SystemParamFunction, StaticSystemParam, SystemId};
use bevy::reflect::TypePath;
pub use executor::{OpExecutor, OpExecutorPlugin, OpExecutorResource};
use thiserror::Error;
pub use tutorial::{InTutorial, Tutorial, TutorialOp, TutorialState};

use crate::prelude::*;

// TODO refactor most of this into a module "op_sys" which will be more generic,
// then the more game-specific stuff defined somewhere else
#[derive(Debug, Default, Deref, DerefMut, Resource)]
pub struct CoreOps(OpExecutor);

pub trait OpErrorUtils {
    type Error;
    fn critical(self) -> Self::Error;
    fn invalid(self) -> Self::Error;
}

impl OpErrorUtils for &str {
    type Error = OpError;
    fn critical(self) -> OpError {
        OpError::OpFailureCritical(self.to_string())
    }
    fn invalid(self) -> Self::Error {
        OpError::InvalidOp(self.to_string())
    }
}

impl<T, E: std::error::Error> OpErrorUtils for Result<T, E> {
    type Error = Result<T, OpError>;
    fn critical(self) -> Result<T, OpError> {
        self.map_err(|e| OpError::OpFailureCritical(e.to_string()))
    }

    fn invalid(self) -> Result<T, OpError> {
        self.map_err(|e| OpError::InvalidOp(e.to_string()))
    }
}

/// A type alias for Result<Metadata, OpError>, different
/// from OpResult because OpResult also contains a copy of the
/// Op.
pub type OpImplResult = Result<Metadata, OpError>;

#[derive(Debug)]
pub struct OpPlugin<T: Op + TypePath + FromReflect>(PhantomData<T>);

impl<T: Op + TypePath + FromReflect> Default for OpPlugin<T> {
    fn default() -> Self {
        OpPlugin(default())
    }
}

impl<T: Op + TypePath + FromReflect> Plugin for OpPlugin<T> {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, sys_register_op::<T>)
            .add_message::<OpResult<T>>();
    }
}

#[derive(Default, Resource)]
struct OpRegistry(HashMap<&'static str, Vec<SystemId<In<OpRequest>>>>);

impl OpRegistry {
    fn add_op_system<T: TypePath>(&mut self, system_id: SystemId<In<OpRequest>>) {
        self.0.entry(T::type_path()).or_default().push(system_id);
    }

    fn get_op_system(&self, type_path: &str, index: usize) -> Option<SystemId<In<OpRequest>>> {
        self.0
            .get(type_path)
            .and_then(|system_ids| system_ids.get(index).copied())
    }
}

#[derive(Debug)]
pub struct OpRegistrar<'a, O: Op + TypePath + FromReflect>(&'a mut World, PhantomData<O>);

impl<'a, O: Op + TypePath + FromReflect> OpRegistrar<'a, O> {
    pub fn register_op<M: 'static, S>(&mut self, opsys: S) -> &mut Self
    where
        S: SystemParamFunction<M, In = In<(Entity, O)>, Out = Result<Metadata, OpError>>,
    {
        let sys_id = self.0.register_system(wrap_op_system(opsys));
        let mut op_reg = self.0.get_resource_or_insert_with(OpRegistry::default);
        op_reg.add_op_system::<O>(sys_id);
        self
    }

    #[deprecated]
    pub fn register_op_exclusive<M: 'static, S>(&mut self, opsys: S) -> &mut Self
    where
        S: SystemParamFunction<M, In = In<(Entity, O)>, Out = Result<Metadata, OpError>>,
    {
        let sys = wrap_exclusive_op_system(self.0, opsys);
        let sys_id = self.0.register_system(sys);
        let mut op_reg = self.0.get_resource_or_insert_with(OpRegistry::default);
        op_reg.add_op_system::<O>(sys_id);
        self
    }
}

fn wrap_op_system<S, M, O>(
    mut op_sys: S,
) -> impl FnMut(In<OpRequest>, StaticSystemParam<S::Param>, MessageWriter<OpResult<O>>)
where
    S: SystemParamFunction<M, In = In<(Entity, O)>, Out = Result<Metadata, OpError>>,
    O: Op + FromReflect,
{
    move |In(OpRequest { op, source }), param, mut evw| {
        let reflect_op = op.into_reflect();
        // TOODO Doing some sketchy cloning here -0 Should I change it to just passing a reference?
        // Or force Op toimplment Clone?
        let op: O =
            FromReflect::from_reflect(&*reflect_op).expect("Unwrap should be good?");
        let op2: O =
            FromReflect::take_from_reflect(reflect_op).expect("Unwrap should be good?");
        // It would be nice if we could pass a reference of Op to the system instead, but that isn't working
        let result = op_sys.run((source, op2), param.into_inner());
        let res = OpResult {
            source,
            op, //: *reflect_op.downcast().unwrap(),
            result,
        };
        evw.write(res);
    }
}

#[deprecated] // TODO I think these can be replaced now that exclusive systems are the same as
              // regular systems
fn wrap_exclusive_op_system<S, M, O>(
    world: &mut World,
    op_sys: S,
) -> impl FnMut(In<OpRequest>, &mut World) + use<S, M, O>
where
    S: SystemParamFunction<M, In = In<(Entity, O)>, Out = Result<Metadata, OpError>>,
    M: 'static,
    O: Op + FromReflect,
{
    let inner_system_id = world.register_system(op_sys);
    move |In(OpRequest { op, source }), world| {
        // let OpRequest { op, source, .. } = op_request;
        let reflect_op = op.into_reflect();
        let op: O =
            FromReflect::from_reflect(&*reflect_op).expect("Unwrap should be good?");
        // It would be nice if we could pass a reference of Op to the system instead, but that isn't working
        let result = world
            .run_system_with(inner_system_id, (source, op))
            .unwrap_or_else(|e| Err(OpError::FrameworkError(format!("{e:?}"))));
        let res: OpResult<O> = OpResult {
            source,
            op: *reflect_op.downcast().unwrap(),
            result,
        };
        world.write_message(res);
    }
}

fn sys_register_op<O: Op + TypePath + FromReflect>(world: &mut World) {
    let op_reg: OpRegistrar<O> = OpRegistrar(world, PhantomData);
    O::register_systems(op_reg);
}

#[derive(Debug)]
pub struct OpRequest {
    source: Entity,
    op: Box<dyn Op>,
}

impl OpRequest {
    fn new<O: Op>(source: Entity, op: O) -> Self {
        OpRequest {
            source,
            op: Box::new(op),
        }
    }
}

pub trait Op: std::fmt::Debug + Sync + Send + Reflect + 'static {
    fn system_index(&self) -> usize;
    fn register_systems(registrar: OpRegistrar<Self>)
    where
        Self: Sized + TypePath + FromReflect;

    fn to_request(self, source: Entity) -> OpRequest
    where
        Self: Sized,
    {
        OpRequest {
            source,
            op: Box::new(self),
        }
    }
}

#[derive(Clone, Debug, Error)]
pub enum OpError {
    /// This error usually means a user or system was trying to perform an OP but it is unsuccessful
    #[error("Invalid op: {0}")]
    InvalidOp(String),
    /// The op doesn't match the system it was called for.
    #[error("Dev error: System called for op that does not match")]
    MismatchedOpSystem,
    /// This error means we encountered an expected error while performing the op but we can continue running
    #[error("Encountered error [{1:3}] running op: {0}")]
    OpFailureRecoverable(String, usize),
    /// This error means we encoutered a failure we are not able to recover from, panic
    #[error("Encountered a fatal error running op: {0}")]
    OpFailureCritical(String),

    #[error("Encountered a framework error when running op: {0}")]
    FrameworkError(String),
}

impl From<String> for OpError {
    fn from(value: String) -> Self {
        Self::InvalidOp(value)
    }
}

impl From<&str> for OpError {
    fn from(value: &str) -> Self {
        Self::InvalidOp(String::from(value))
    }
}

#[derive(Clone, Debug, Message, getset::CopyGetters, getset::Getters)]
pub struct OpResult<O> {
    #[getset(get_copy = "pub")]
    pub source: Entity,
    #[getset(get = "pub")]
    pub op: O,
    #[getset(get = "pub")]
    pub result: Result<Metadata, OpError>,
}

#[cfg(test)]
mod test {
    use super::*;

    #[derive(Debug, Default, Deref, DerefMut, Resource)]
    pub struct ExampleExecutor(OpExecutor);

    #[derive(Debug, Default, Reflect, PartialEq)]
    pub enum ExampleOp {
        #[default]
        ExampleOne,
        ExampleTwo,
    }

    impl Op for ExampleOp {
        fn register_systems(mut registrar: OpRegistrar<Self>) {
            registrar
                .register_op(|In((_, op))| {
                    println!("Hello from One: {op:?}!");
                    Ok(Metadata::default())
                })
                .register_op(|In((_, op)), mut count: Local<usize>| {
                    *count += 1;
                    let modulo = *count % 2;
                    println!("Hello from Two: {op:?} count: {count:?}! Module {modulo}");
                    if modulo == 0 {
                        Err("Bad luck, getting an even number")?;
                    }
                    Ok(Metadata::default())
                });
        }

        fn system_index(&self) -> usize {
            match self {
                Self::ExampleOne => 0,
                Self::ExampleTwo => 1,
            }
        }
    }

    #[test]
    fn test_op_system() {
        let mut app = App::new();
        app.add_plugins((
            OpExecutorPlugin::<ExampleExecutor>::default(),
            OpPlugin::<ExampleOp>::default(),
        ))
        .add_systems(Startup, |mut ops: ResMut<ExampleExecutor>| {
            ops.request(Entity::PLACEHOLDER, ExampleOp::ExampleOne);
            ops.request(Entity::PLACEHOLDER, ExampleOp::ExampleTwo);
            ops.request(Entity::PLACEHOLDER, ExampleOp::ExampleTwo);
            ops.request(Entity::PLACEHOLDER, ExampleOp::ExampleTwo);
        })
        .add_systems(PostUpdate, |mut evr: MessageReader<OpResult<ExampleOp>>| {
            let results: Vec<_> = evr.read().collect();
            assert!(
                matches!(
                    results[0],
                    OpResult {
                        source: _,
                        op: ExampleOp::ExampleOne,
                        result: Ok(_)
                    }
                ),
                "Result one should match"
            );
            assert_eq!(Entity::PLACEHOLDER, results[0].source());
            assert!(
                matches!(
                    results[1],
                    OpResult {
                        source: _,
                        op: ExampleOp::ExampleTwo,
                        result: Ok(_)
                    }
                ),
                "Result two should match"
            );
            assert_eq!(Entity::PLACEHOLDER, results[1].source());
            assert!(
                matches!(
                    results[2],
                    OpResult {
                        source: _,
                        op: ExampleOp::ExampleTwo,
                        result: Err(OpError::InvalidOp(_))
                    }
                ),
                "Result three should match"
            );
            assert_eq!(Entity::PLACEHOLDER, results[2].source());
            assert_eq!(
                results[2].result().as_ref().unwrap_err().to_string(),
                "Invalid op: Bad luck, getting an even number"
            );
            assert!(
                matches!(
                    results[3],
                    OpResult {
                        source: _,
                        op: ExampleOp::ExampleTwo,
                        result: Ok(_)
                    }
                ),
                "Result four should match"
            );
            assert_eq!(Entity::PLACEHOLDER, results[3].source());
        });
        app.update();
    }
}
